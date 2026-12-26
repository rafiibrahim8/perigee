//! What happens after the panel was killed.

use std::{
    env,
    fs::{self, Permissions},
    os::unix::{fs::PermissionsExt, process::ExitStatusExt},
    process::{Command, Stdio},
    thread::{scope, sleep},
    time::Duration,
};

use perigee_net::{Carrier, Scope, Tunnel, TunnelError};

use crate::world::{JOURNAL, World, run};

const STEPS: &str = "steps";
const HOOKS: [&str; 4] = ["PreUp", "PostUp", "PreDown", "PostDown"];
const PARTS: usize = 4;
const USUAL: &str = "usual";
const ONLY_POST_DOWN: &str = "PostDown";
pub const WITH_DEFAULT_ROUTE: &str = "default route";
pub const WITH_DRIVER: &str = "driver";

/// Has everything that recovery could forget.
fn complete(mut world: World) -> World {
    // The program in the middle of each hook is a step to be killed at.
    let note = |hook: &str| {
        let ran = world.path("ran");
        let ran = ran.display();
        format!("echo {hook} >> {ran}; ip link show dev lo >/dev/null; echo {hook}Done >> {ran}")
    };
    let [pre_up, post_up, pre_down, post_down] = HOOKS.map(note);
    world.saved.hooks.pre_up = pre_up;
    world.saved.hooks.post_up = post_up;
    world.saved.hooks.pre_down = pre_down;
    world.saved.hooks.post_down = post_down;
    world.saved.interface.firewall_enabled = true;
    let site = world.site("0/24");
    let gateway = world.saved.clients.last_mut().unwrap();
    gateway.server_allowed_ips = vec![site];
    world
}

fn prepared(world: World, kind: &str) -> World {
    let mut world = complete(world);
    if kind == ONLY_POST_DOWN {
        let hooks = &mut world.saved.hooks;
        for hook in [&mut hooks.pre_up, &mut hooks.post_up, &mut hooks.pre_down] {
            hook.clear();
        }
    }
    if kind == WITH_DRIVER {
        world.change_carrier(Carrier::Program);
    }
    if kind == WITH_DEFAULT_ROUTE {
        // The life disables this client, which undoes the default route.
        let client = world.saved.clients.first_mut().unwrap();
        client.server_allowed_ips = vec!["0.0.0.0/0".to_owned(), "::/0".to_owned()];
    }
    world
}

/// Not a test of its own. The others run this in another process and kill it.
#[test]
#[ignore = "changes interfaces"]
fn a_life_to_be_ended() {
    let (Ok(folder), Ok(number)) = (env::var("CRASH_FOLDER"), env::var("CRASH_NUMBER")) else {
        return;
    };
    let kind = env::var("CRASH_KIND").unwrap();
    let mut world = prepared(World::at(number.parse().unwrap(), folder.into()), &kind);
    fs::write(world.path("pid"), std::process::id().to_string()).unwrap();
    world.apply(Scope::Restart).unwrap();
    world.saved.clients[0].enabled = false;
    world.apply(Scope::Changes).unwrap();
    world.apply(Scope::Restart).unwrap();
    world.tunnel.stop().unwrap();
}

/// Returns whether the life was ended, or got to its natural end.
fn live_until(world: &World, moment: &str) -> bool {
    live_with(world, moment, USUAL)
}

fn live_with(world: &World, moment: &str, kind: &str) -> bool {
    let life = "recovery::a_life_to_be_ended";
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--exact", life, "--include-ignored"]);
    command.env("CRASH", moment);
    command.env("CRASH_KIND", kind);
    command.env("CRASH_FOLDER", &world.folder);
    command.env("CRASH_NUMBER", world.number.to_string());
    command.stdout(Stdio::null()).stderr(Stdio::null());
    let status = command.status().unwrap();
    let was_killed = status.signal() == Some(9);
    assert!(was_killed || status.success(), "{moment}: {status}");
    was_killed
}

#[test]
#[ignore = "changes interfaces"]
fn every_step_can_be_the_last_1() {
    survive_every_step(USUAL, 0, PARTS, &|_| {});
}

#[test]
#[ignore = "changes interfaces"]
fn every_step_can_be_the_last_2() {
    survive_every_step(USUAL, 1, PARTS, &|_| {});
}

#[test]
#[ignore = "changes interfaces"]
fn every_step_can_be_the_last_3() {
    survive_every_step(USUAL, 2, PARTS, &|_| {});
}

#[test]
#[ignore = "changes interfaces"]
fn every_step_can_be_the_last_4() {
    survive_every_step(USUAL, 3, PARTS, &|_| {});
}

#[test]
#[ignore = "changes interfaces"]
fn post_down_runs_although_the_interface_is_already_gone() {
    let is_due = |world: &World| {
        let journal = fs::read_to_string(world.path(JOURNAL)).unwrap_or_default();
        let has = |text| journal.contains(text);
        !world.exists() && has("\"is_going_down\":true") && has("\"hook\":null")
    };
    let mut steps = (1..100).map(|step| {
        let world = prepared(World::new(), ONLY_POST_DOWN);
        assert!(live_with(&world, &format!("after {step}"), ONLY_POST_DOWN));
        world
    });
    let mut world = steps.find(is_due).unwrap();
    assert_eq!(world.hooks_that_ran(), "");
    let journal = fs::read_to_string(world.path(JOURNAL)).unwrap();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "PostDown PostDownDone");

    // Unless this is a new network, which the start hooks never saw.
    world.saved.hooks.post_down.clear();
    world.apply(Scope::Restart).unwrap();
    world.tunnel.stop().unwrap();
    world.hooks_that_ran();
    fs::write(world.path(JOURNAL), journal).unwrap();
    fs::set_permissions(world.path(JOURNAL), Permissions::from_mode(0o600)).unwrap();
    world.move_to_new_container();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "");
}

#[test]
#[ignore = "changes interfaces"]
fn a_finished_start_hook_is_undone_and_does_not_wait_for_anyone() {
    let mut steps = (1..100).map(|step| {
        let world = complete(World::new());
        assert!(live_until(&world, &format!("before {step}")));
        let ran = world.hooks_that_ran();
        (world, ran)
    });
    let (world, _) = steps.find(|(_, ran)| ran.ends_with("PostUpDone")).unwrap();
    world.apply(Scope::Restart).unwrap();
    let ran = world.hooks_that_ran();
    assert!(
        ran.starts_with("PreDown PreDownDone PostDown PostDownDone PreUp"),
        "{ran}"
    );
}

#[test]
#[ignore = "changes interfaces"]
fn stopping_at_once_removes_what_a_crash_left() {
    let mut world = World::new();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    world.forget();
    world.tunnel.stop().unwrap();
    assert!(!world.exists());
    assert_eq!(world.hooks_that_ran(), "PreDown PostDown");
    assert!(!world.path(JOURNAL).exists());
}

/// Afterwards, the given check must pass, too.
pub fn survive_every_step(kind: &str, part: usize, parts: usize, check: &dyn Fn(&str)) {
    let moments = moments_of_a_life(kind);
    assert!(moments.len() > 60, "only {moments:?}");
    for moment in moments.iter().skip(part).step_by(parts) {
        let world = prepared(World::new(), kind);
        assert!(live_with(&world, moment, kind), "{moment} never came");
        nothing_leaks(&world, moment, kind);
        recovers(&world, moment);
        check(moment);
    }
}

/// Before and after every step. It makes no difference whether a question was
/// answered, so there is only one moment for those.
fn moments_of_a_life(kind: &str) -> Vec<String> {
    let world = prepared(World::new(), kind);
    assert!(!live_with(&world, "never", kind));
    let steps = fs::read_to_string(world.path(STEPS)).unwrap();
    let moments = steps.lines().zip(1..).flat_map(|(command, step)| {
        let is_question = command
            .split(' ')
            .any(|word| matches!(word, "show" | "get"));
        let after = (!is_question).then(|| format!("after {step}"));
        [Some(format!("before {step}")), after]
    });
    moments.flatten().collect()
}

fn nothing_leaks(world: &World, moment: &str, kind: &str) {
    // Without a driver, or before it starts, nobody gets through.
    let peers = Command::new("wg")
        .args(["show", &world.name, "peers"])
        .output()
        .unwrap();
    let is_there = world.exists() && kind != WITH_DRIVER;
    assert!(peers.status.success() || !is_there, "{moment}: {peers:?}");
    if peers.stdout.is_empty() {
        return;
    }
    let chain = format!("WG_CLIENTS_{}", world.name);
    for program in ["iptables", "ip6tables"] {
        let rules = world.rules(program);
        for entrance in ["FORWARD", "INPUT"] {
            let jump = format!("-A {entrance} -i {} -j {chain}", world.name);
            let start = format!("-A {entrance} ");
            let first = rules.iter().find(|rule| rule.starts_with(&start));
            assert_eq!(first, Some(&jump), "{moment}: {rules:?}");
        }
        let refuse_others = format!("-A {chain} -j DROP");
        assert_eq!(rules.last(), Some(&refuse_others), "{moment}");
    }
}

fn recovers(world: &World, moment: &str) {
    let started = world.apply(Scope::Restart);
    let has_waited = match &started {
        Ok(()) => false,
        Err(TunnelError::NeedsAttention(_)) => true,
        Err(other) => panic!("{moment}: {other}"),
    };
    if has_waited {
        assert!(!world.exists(), "{moment}");
        assert_eq!(world.tunnel.unfinished(), None, "{moment}");
        world.apply(Scope::Restart).unwrap();
    }
    assert_eq!(world.peers().len(), 3, "{moment}");
    let jumps = world.rules("iptables").into_iter();
    assert_eq!(
        jumps.filter(|rule| rule.contains(" -i ")).count(),
        2,
        "{moment}"
    );
    world.tunnel.stop().unwrap();
    assert!(!world.exists(), "{moment}");
    for program in ["iptables", "ip6tables"] {
        assert!(world.rules(program).is_empty(), "{moment}");
    }
    assert!(!world.path(JOURNAL).exists(), "{moment}");
    hooks_are_balanced(&world.hooks_that_ran(), has_waited, moment);
}

/// Stop hooks undo start hooks that succeeded, and nothing runs twice.
fn hooks_are_balanced(ran: &str, has_waited: bool, moment: &str) {
    for life in ran.split("PreUp ").skip(1) {
        let is_known = |hook: &&str| HOOKS.contains(hook);
        let hooks: Vec<_> = life.split(' ').filter(is_known).collect();
        assert!(
            HOOKS[1..].starts_with(&hooks),
            "{moment}: {hooks:?} in {ran}"
        );
        let is_complete = hooks.len() == 3 || !life.contains("PostUpDone");
        assert!(is_complete || has_waited, "{moment}: {ran}");
        assert!(
            hooks.len() < 2 || life.contains("PostUpDone"),
            "{moment}: {ran}"
        );
    }
}

#[test]
#[ignore = "changes interfaces"]
fn a_tunnel_that_was_left_running_is_replaced() {
    let mut world = World::new();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    let index = world.index();
    // The hooks of the old tunnel still belong to it.
    world.saved.hooks.pre_down.clear();
    world.forget();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "PreDown PostDown PreUp PostUp");
    assert_ne!(world.index(), index);
}

#[test]
#[ignore = "changes interfaces"]
fn a_failed_hook_is_not_forgotten() {
    let mut world = World::new();
    world.saved.hooks.post_up = "false".to_owned();
    let advice = world.needs_attention(Scope::Restart);
    for _ in 0..2 {
        world.tunnel.stop().unwrap();
        world.forget();
        assert_eq!(world.needs_attention(Scope::Restart), advice);
        assert_eq!(world.tunnel.unfinished(), None);
    }
    world.saved.hooks.post_up.clear();
    world.apply(Scope::Restart).unwrap();
    world.forget();
    world.apply(Scope::Restart).unwrap();
}

#[test]
#[ignore = "changes interfaces"]
fn a_hook_that_was_ended_by_stopping_is_noticed_in_the_same_network() {
    let mut world = World::new();
    let begun = world.path("begun");
    world.saved.hooks.post_up = format!("touch {}; sleep 60", begun.display());
    scope(|scope| {
        let start = scope.spawn(|| world.apply(Scope::Restart));
        while !begun.exists() {
            sleep(Duration::from_millis(10));
        }
        world.tunnel.hurry();
        world.tunnel.stop().unwrap();
        start.join().unwrap().unwrap_err();
    });
    world.saved.hooks.post_up.clear();
    let journal = world.path(JOURNAL);
    let text = fs::read_to_string(&journal).unwrap();
    world.forget();
    assert!(world.needs_attention(Scope::Restart).contains("PostUp"));

    // In a new container, nothing is left of the hook.
    world.forget();
    let elsewhere = text.replace("\"network\":\"", "\"network\":\"x");
    fs::write(&journal, elsewhere).unwrap();
    world.apply(Scope::Restart).unwrap();
    world.tunnel.stop().unwrap();

    // Even if its network has the same number.
    fs::write(&journal, text).unwrap();
    fs::set_permissions(&journal, Permissions::from_mode(0o600)).unwrap();
    world.move_to_new_container();
    world.apply(Scope::Restart).unwrap();
}

#[test]
#[ignore = "changes interfaces"]
fn an_interface_of_someone_else_does_not_become_ours() {
    let mut world = World::new();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    run("ip", &["link", "delete", "dev", &world.name]);
    run(
        "ip",
        &["link", "add", "dev", &world.name, "type", "wireguard"],
    );
    let index = world.index();
    world.forget();
    let taken = world.apply(Scope::Restart);
    assert!(matches!(taken, Err(TunnelError::NameTaken(_))), "{taken:?}");
    world.tunnel.stop().unwrap();
    assert_eq!(world.index(), index);
    assert_eq!(world.hooks_that_ran(), "");
    run("ip", &["link", "delete", "dev", &world.name]);
}

#[test]
#[ignore = "changes interfaces"]
fn a_lost_interface_may_belong_to_another_network() {
    let mut world = World::new();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    run("ip", &["link", "delete", "dev", &world.name]);
    world.move_to_new_container();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "PreUp PostUp");

    // The same after a crash in the middle of a hook.
    world.tunnel.stop().unwrap();
    let mut world = complete(World::new());
    let in_first_hook = (1..100)
        .map(|step| format!("before {step}"))
        .find(|moment| {
            assert!(live_until(&world, moment));
            let _ = fs::remove_file(world.path(STEPS));
            fs::read_to_string(world.path("ran")).is_ok()
        });
    assert!(in_first_hook.is_some() && world.exists());
    run("ip", &["link", "delete", "dev", &world.name]);
    world.move_to_new_container();
    world.apply(Scope::Restart).unwrap();
}

#[test]
#[ignore = "changes interfaces"]
fn commands_that_others_could_have_written_do_not_run() {
    let mut world = World::new();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    let index = world.index();
    fs::set_permissions(world.path(JOURNAL), Permissions::from_mode(0o666)).unwrap();
    world.forget();
    let advice = world.needs_attention(Scope::Restart);
    assert!(advice.contains("others can change it"), "{advice}");
    assert_eq!(world.hooks_that_ran(), "");
    assert_eq!(world.index(), index);
    run("ip", &["link", "delete", "dev", &world.name]);
    world.apply(Scope::Restart).unwrap();
    assert!(world.path("perigee-recovery.unread").exists());
}

#[test]
#[ignore = "changes interfaces"]
fn a_journal_that_someone_repairs_is_used() {
    for is_asked_again_by in ["another start", "an administrator"] {
        let mut world = World::new();
        world.record_hooks();
        world.apply(Scope::Restart).unwrap();
        world.hooks_that_ran();
        let journal = world.path(JOURNAL);
        let before = fs::read_to_string(&journal).unwrap();
        fs::set_permissions(&journal, Permissions::from_mode(0o640)).unwrap();
        world.forget();
        world.needs_attention(Scope::Restart);
        world.needs_attention(Scope::Changes);
        if is_asked_again_by == "another start" {
            world.tunnel.stop().unwrap();
            world.forget();
        }
        assert_eq!(fs::read_to_string(&journal).unwrap(), before);
        fs::set_permissions(&journal, Permissions::from_mode(0o600)).unwrap();
        world.apply(Scope::Restart).unwrap();
        assert_eq!(world.hooks_that_ran(), "PreDown PostDown PreUp PostUp");
    }
}

#[test]
#[ignore = "changes interfaces"]
fn rules_do_not_stay_if_ipv6_was_turned_off_meanwhile() {
    let mut world = World::new();
    world.saved.interface.firewall_enabled = true;
    world.apply(Scope::Restart).unwrap();
    assert!(!world.rules("ip6tables").is_empty());
    world.forget_ipv6();
    world.saved.interface.firewall_enabled = false;
    world.apply(Scope::Restart).unwrap();
    assert!(world.rules("ip6tables").is_empty());
    assert!(world.rules("iptables").is_empty());
}

#[test]
#[ignore = "changes interfaces"]
fn rules_are_not_forgotten_while_someone_else_has_the_name() {
    let mut world = World::new();
    world.saved.interface.firewall_enabled = true;
    world.apply(Scope::Restart).unwrap();
    world.replace_interface();
    let rules = world.rules("iptables");
    world.forget();
    for _ in 0..2 {
        let taken = world.apply(Scope::Restart);
        assert!(matches!(taken, Err(TunnelError::NameTaken(_))), "{taken:?}");
        assert_eq!(world.tunnel.unfinished(), Some(Scope::Restart));
        assert_eq!(world.rules("iptables"), rules);
    }
    world.tunnel.stop().unwrap_err();
    run("ip", &["link", "delete", "dev", &world.name]);
    world.forget();
    world.tunnel.stop().unwrap();
    assert!(world.rules("iptables").is_empty());
}

/// Even if the container is a new one.
#[test]
#[ignore = "needs the network of the computer"]
fn in_its_own_network_the_panel_knows_that_nothing_is_new() {
    let mut world = World::new();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    run("ip", &["link", "delete", "dev", &world.name]);
    world.move_to_new_container();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "PostDown PreUp PostUp");
}

#[test]
#[ignore = "changes interfaces"]
fn a_removed_interface_still_gets_its_post_down_after_a_crash() {
    let mut world = World::new();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    run("ip", &["link", "delete", "dev", &world.name]);
    world.forget();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "PostDown PreUp PostUp");
}

#[test]
#[ignore = "changes interfaces"]
fn repairing_the_journal_does_not_hide_its_warning() {
    let mut world = World::new();
    world.record_hooks();
    world.saved.hooks.post_up += "; false";
    let advice = world.needs_attention(Scope::Restart);
    world.saved.hooks.post_up.clear();
    world.hooks_that_ran();
    fs::set_permissions(world.path(JOURNAL), Permissions::from_mode(0o640)).unwrap();
    world.forget();
    assert_ne!(world.needs_attention(Scope::Restart), advice);
    fs::set_permissions(world.path(JOURNAL), Permissions::from_mode(0o600)).unwrap();
    assert_eq!(world.needs_attention(Scope::Restart), advice);
    assert_eq!(world.hooks_that_ran(), "");
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "PreUp");
}

#[test]
#[ignore = "changes interfaces"]
fn a_renamed_interface_proves_that_the_network_is_the_same() {
    let mut world = World::new();
    world.record_hooks();
    world.apply(Scope::Restart).unwrap();
    world.hooks_that_ran();
    let renamed = format!("{}x", world.name);
    run("ip", &["link", "set", "dev", &world.name, "name", &renamed]);
    world.move_to_new_container();
    world.apply(Scope::Restart).unwrap();
    assert_eq!(world.hooks_that_ran(), "PostDown PreUp PostUp");
    assert!(!run("ip", &["-brief", "link"]).contains(&renamed));
}

#[test]
#[ignore = "changes interfaces"]
fn without_a_journal_there_is_no_tunnel() {
    let mut world = World::new();
    world.record_hooks();
    // Nothing can be written there.
    let obstacle = world.path(&format!("{JOURNAL}.new"));
    fs::create_dir(&obstacle).unwrap();
    world.fails(Scope::Restart);
    assert!(!world.exists());
    assert_eq!(world.hooks_that_ran(), "");
    fs::remove_dir(obstacle).unwrap();
    world.apply(Scope::Restart).unwrap();
}

#[test]
#[ignore = "changes interfaces"]
fn a_firewall_that_was_turned_on_later_is_not_forgotten() {
    let mut world = World::started();
    world.saved.interface.firewall_enabled = true;
    world.apply(Scope::Changes).unwrap();
    world.forget();
    world.saved.interface.firewall_enabled = false;
    world.apply(Scope::Restart).unwrap();
    for program in ["iptables", "ip6tables"] {
        assert!(world.rules(program).is_empty());
    }
}

#[test]
#[ignore = "changes interfaces"]
fn the_rules_of_a_successor_stay() {
    let mut world = World::new();
    world.saved.interface.firewall_enabled = true;
    world.apply(Scope::Restart).unwrap();
    run("ip", &["link", "delete", "dev", &world.name]);
    run(
        "ip",
        &["link", "add", "dev", &world.name, "type", "wireguard"],
    );
    // Another panel filters its tunnel in the same chain.
    let chain = format!("WG_CLIENTS_{}", world.name);
    run("iptables", &["-w", "5", "-F", &chain]);
    run("iptables", &["-w", "5", "-A", &chain, "-j", "REJECT"]);
    let rules = world.rules("iptables");
    world.tunnel.stop().unwrap();
    assert_eq!(world.rules("iptables"), rules);
    run("ip", &["link", "delete", "dev", &world.name]);
    world.apply(Scope::Restart).unwrap();
}
