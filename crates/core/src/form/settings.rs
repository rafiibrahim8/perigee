use super::{
    Fields, Valid,
    obfuscation::{ShapeNames, packet_shape},
    rule,
};
use crate::{
    model::{Hooks, PeerObfuscation},
    secret::Secret,
};

form! {
    pub struct ServerSetup {
        host: String = required("host", rule::host),
        port: u16 = required("port", rule::port),
    }
}

form! {
    /// The contents of a backup file from wg-easy 14.
    pub struct LegacyImport {
        file: Secret = required("file", rule::backup_file),
    }
}

form! {
    pub struct GeneralUpdate {
        session_timeout: u32 = required(
            "sessionTimeout",
            rule::whole_number(Some("validation.general.sessionTimeout"), 0..=u32::MAX)
        ),
        metrics_prometheus: bool = required("metricsPrometheus", rule::switch),
        metrics_json: bool = required("metricsJson", rule::switch),
        metrics_password: Option<Secret> = required(
            "metricsPassword",
            rule::nullable(rule::metrics_password)
        ),
    }
}

form! {
    /// What new clients start with, and where they connect to.
    pub struct DefaultsUpdate {
        host: String = required("host", rule::host),
        port: u16 = required("port", rule::port),
        mtu: Option<u32> = required("defaultMtu", rule::nullable(rule::mtu)),
        persistent_keepalive: u32 = required("defaultPersistentKeepalive", rule::keepalive),
        generate_pre_shared_key: bool = required("defaultGeneratePreSharedKey", rule::switch),
        dns: Vec<String> = required("defaultDns", rule::dns),
        allowed_ips: Vec<String> = required("defaultAllowedIps", rule::allowed_ips),
        ..obfuscation: PeerObfuscation = default_packet_shape,
    }
}

fn default_packet_shape(fields: &mut Fields) -> Valid<PeerObfuscation> {
    const NAMES: ShapeNames = ShapeNames(
        ["defaultJC", "defaultJMin", "defaultJMax"],
        [
            "defaultI1",
            "defaultI2",
            "defaultI3",
            "defaultI4",
            "defaultI5",
        ],
    );
    packet_shape(fields, &NAMES)
}

form! {
    /// Defaults that come from the environment.
    pub struct InitialDefaults {
        dns: Option<Vec<String>> = required("INIT_DNS", rule::nullable(rule::dns)),
        allowed_ips: Option<Vec<String>> = required(
            "INIT_ALLOWED_IPS",
            rule::nullable(rule::allowed_ips)
        ),
    }
}

form! {
    pub struct HooksUpdate {
        ..hooks: Hooks = hooks,
    }
}

/// Hooks may span lines. They become one line when written to a file.
pub fn hooks(fields: &mut Fields) -> Valid<Hooks> {
    let pre_up = fields.required("preUp", rule::free_text);
    let post_up = fields.required("postUp", rule::free_text);
    let pre_down = fields.required("preDown", rule::free_text);
    let post_down = fields.required("postDown", rule::free_text);
    Some(Hooks {
        pre_up: pre_up?,
        post_up: post_up?,
        pre_down: pre_down?,
        post_down: post_down?,
    })
}
