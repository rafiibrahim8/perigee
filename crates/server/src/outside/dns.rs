//! The little of DNS (RFC 1035) that finding our own address takes.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    A,
    Aaaa,
    Ptr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    V4(Ipv4Addr),
    V6(Ipv6Addr),
    Name(String),
}

const HEADER_LENGTH: usize = 12;
const RECURSION_DESIRED: u16 = 0x0100;
const IS_ANSWER: u16 = 0x8000;
const IS_TRUNCATED: u16 = 0x0200;
const ERROR_CODE: u16 = 0x000f;
const INTERNET: u16 = 1;
const POINTER: u8 = 0b1100_0000;
const LONGEST_LABEL: usize = 63;
const LONGEST_NAME: usize = 253;
const MOST_POINTERS: usize = 16;

impl Kind {
    const fn code(self) -> u16 {
        match self {
            Self::A => 1,
            Self::Aaaa => 28,
            Self::Ptr => 12,
        }
    }
}

pub fn question(id: u16, name: &str, kind: Kind) -> Option<Vec<u8>> {
    let mut message = Vec::new();
    for field in [id, RECURSION_DESIRED, 1, 0, 0, 0] {
        message.extend(field.to_be_bytes());
    }
    for label in name.split('.') {
        let is_usable = (1..=LONGEST_LABEL).contains(&label.len());
        let length = u8::try_from(label.len()).ok().filter(|_| is_usable)?;
        message.push(length);
        message.extend(label.as_bytes());
    }
    message.push(0);
    message.extend(kind.code().to_be_bytes());
    message.extend(INTERNET.to_be_bytes());
    Some(message)
}

/// The name under which the owner of an address publishes its host name.
pub fn reverse_name(address: IpAddr) -> String {
    match address {
        IpAddr::V4(address) => {
            let [a, b, c, d] = address.octets();
            format!("{d}.{c}.{b}.{a}.in-addr.arpa")
        }
        IpAddr::V6(address) => {
            let digits = format!("{:032x}", u128::from(address));
            let digits: String = digits
                .chars()
                .rev()
                .flat_map(|digit| [digit, '.'])
                .collect();
            format!("{digits}ip6.arpa")
        }
    }
}

/// Nothing if this is not an answer to exactly this question.
pub fn records(answer: &[u8], question: &[u8], kind: Kind) -> Option<Vec<Record>> {
    let mut reader = Reader {
        message: answer,
        position: 0,
    };
    let id = reader.number()?;
    let flags = reader.number()?;
    let is_usable = flags & IS_ANSWER != 0 && flags & (IS_TRUNCATED | ERROR_CODE) == 0;
    if id.to_be_bytes() != *question.get(..2)? || !is_usable {
        return None;
    }
    let questions = reader.number()?;
    let answers = reader.number()?;
    reader.bytes(4)?;
    let asked = question.get(HEADER_LENGTH..)?;
    if questions != 1 || !reader.bytes(asked.len())?.eq_ignore_ascii_case(asked) {
        return None;
    }
    let mut records = Vec::new();
    for _ in 0..answers {
        reader.name()?;
        let (code, class) = (reader.number()?, reader.number()?);
        reader.bytes(4)?;
        let length = usize::from(reader.number()?);
        let end = reader.position + length;
        if code == kind.code() && class == INTERNET {
            records.push(reader.record(kind, length)?);
        }
        reader.position = end;
    }
    Some(records)
}

struct Reader<'a> {
    message: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.position.checked_add(count)?;
        let bytes = self.message.get(self.position..end)?;
        self.position = end;
        Some(bytes)
    }

    fn byte(&mut self) -> Option<u8> {
        self.bytes(1)?.first().copied()
    }

    fn number(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.bytes(2)?.try_into().ok()?))
    }

    fn record(&mut self, kind: Kind, length: usize) -> Option<Record> {
        Some(match kind {
            Kind::A => {
                let octets: [u8; 4] = self.bytes(length)?.try_into().ok()?;
                Record::V4(octets.into())
            }
            Kind::Aaaa => {
                let octets: [u8; 16] = self.bytes(length)?.try_into().ok()?;
                Record::V6(octets.into())
            }
            Kind::Ptr => Record::Name(self.name()?),
        })
    }

    /// Names may continue at an earlier place, but not in a circle.
    fn name(&mut self) -> Option<String> {
        let mut labels: Vec<String> = Vec::new();
        let mut end = None;
        let mut pointers = 0;
        loop {
            let length = self.byte()?;
            if length & POINTER == POINTER {
                let low = self.byte()?;
                end.get_or_insert(self.position);
                pointers += 1;
                if pointers > MOST_POINTERS {
                    return None;
                }
                self.position = usize::from(u16::from_be_bytes([length & !POINTER, low]));
            } else if length == 0 {
                break;
            } else {
                let label = self.bytes(length.into())?;
                let is_host_name = label
                    .iter()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
                if !is_host_name || usize::from(length) > LONGEST_LABEL {
                    return None;
                }
                labels.push(String::from_utf8(label.to_vec()).ok()?);
            }
        }
        self.position = end.unwrap_or(self.position);
        let name = labels.join(".");
        (name.len() <= LONGEST_NAME).then_some(name)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const ID: u16 = 0x1234;

    fn answer(question: &[u8], records: &[(u16, &[u8])]) -> Vec<u8> {
        let mut message = question.to_vec();
        message[2] |= 0x80;
        message[7] = u8::try_from(records.len()).unwrap();
        for (code, data) in records {
            message.extend([0xc0, 12]);
            message.extend(code.to_be_bytes());
            message.extend([0, 1, 0, 0, 0, 60]);
            message.extend(u16::try_from(data.len()).unwrap().to_be_bytes());
            message.extend(*data);
        }
        message
    }

    #[test]
    fn addresses_are_read_and_other_records_skipped() {
        let question = question(ID, "myip.opendns.com", Kind::A).unwrap();
        let answer = answer(&question, &[(5, &[0xc0, 12]), (1, &[192, 0, 2, 7])]);
        let address = Record::V4(Ipv4Addr::new(192, 0, 2, 7));
        assert_eq!(records(&answer, &question, Kind::A), Some(vec![address]));
    }

    #[test]
    fn names_may_point_to_an_earlier_place() {
        let question = question(ID, "7.2.0.192.in-addr.arpa", Kind::Ptr).unwrap();
        // "vpn" and then the "arpa" of the question.
        let answer = answer(&question, &[(12, &[3, b'v', b'p', b'n', 0xc0, 30])]);
        let name = Record::Name("vpn.arpa".to_owned());
        assert_eq!(records(&answer, &question, Kind::Ptr), Some(vec![name]));
    }

    #[test]
    fn names_that_never_end_or_hold_markup_are_refused() {
        let question = question(ID, "a.arpa", Kind::Ptr).unwrap();
        let start = u8::try_from(question.len() + 12).unwrap();
        for name in [&[0xc0, start][..], &[3, b'<', b'b', b'>', 0], &[9, b'a']] {
            let answer = answer(&question, &[(12, name)]);
            assert_eq!(records(&answer, &question, Kind::Ptr), None);
        }
    }

    #[test]
    fn only_the_answer_to_this_question_counts() {
        let ours = question(ID, "myip.opendns.com", Kind::A).unwrap();
        let address: &[(u16, &[u8])] = &[(1, &[192, 0, 2, 7])];
        for theirs in [
            question(ID + 1, "myip.opendns.com", Kind::A).unwrap(),
            question(ID, "myip.opendns.net", Kind::A).unwrap(),
            question(ID, "myip.opendns.com", Kind::Aaaa).unwrap(),
        ] {
            assert_eq!(records(&answer(&theirs, address), &ours, Kind::A), None);
        }
        assert_eq!(records(&ours, &ours, Kind::A), None);
        let mut failed = answer(&ours, address);
        failed[3] |= 3;
        assert_eq!(records(&failed, &ours, Kind::A), None);
    }

    #[test]
    fn reverse_names_follow_the_standard() {
        assert_eq!(
            reverse_name("192.0.2.7".parse().unwrap()),
            "7.2.0.192.in-addr.arpa"
        );
        assert_eq!(
            reverse_name("2001:db8::567:89ab".parse().unwrap()),
            "b.a.9.8.7.6.5.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa"
        );
    }

    proptest! {
        #[test]
        fn no_answer_can_break_the_reader(tail in prop::collection::vec(any::<u8>(), 0..300)) {
            for kind in [Kind::A, Kind::Aaaa, Kind::Ptr] {
                let question = question(ID, "a.b", kind).unwrap();
                let mut answer = answer(&question, &[]);
                answer[7] = 9;
                answer.extend(&tail);
                records(&answer, &question, kind);
                records(&tail, &question, kind);
            }
        }
    }
}
