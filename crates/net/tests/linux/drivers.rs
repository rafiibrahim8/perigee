//! Programs that carry the traffic instead of the kernel.

use std::{fs, path::PathBuf, thread::sleep, time::Duration};

use perigee_net::{Carrier, Scope, Tunnel, supports};

use crate::{
    recovery::{WITH_DRIVER, survive_every_step},
    world::{World, protocol, run},
};

const PARTS: usize = 2;

fn with_driver() -> World {
    let mut world = World::new();
    world.change_carrier(Carrier::Program);
    world.apply(Scope::Restart).unwrap();
    world
}

/// The numbers of the programs that control an interface.
fn drivers_of(world: &World) -> Vec<String> {
    let is_driver = |folder: &PathBuf| {
        let command = fs::read_to_string(folder.join("cmdline")).unwrap_or_default();
        let is_running = fs::read_link(folder.join("exe")).is_ok();
        let words: Vec<_> = command.split('\0').collect();
        is_running
            && words.iter().any(|word| word.ends_with("-go"))
            && words.contains(&world.name.as_str())
    };
    let entries = fs::read_dir("/proc").unwrap();
    let folders = entries.map(|entry| entry.unwrap().path()).filter(is_driver);
    let numbers = folders.map(|folder| folder.file_name().unwrap().to_str().unwrap().to_owned());
    numbers.collect()
}

fn signal_drivers_of(world: &World, signal: &str) {
    let numbers = drivers_of(world).join(" ");
    run("bash", &["-c", &format!("kill {signal} {numbers}")]);
}

#[test]
#[ignore = "changes interfaces"]
fn a_driver_does_what_the_kernel_does() {
    let mut world = with_driver();
    let details = run("ip", &["-details", "link", "show", "dev", &world.name]);
    assert!(details.contains("tun type tun"), "{details}");
    assert_eq!(world.peers().len(), 3);
    let index = world.index();
    world.saved.clients[0].enabled = false;
    world.saved.interface.firewall_enabled = true;
    world.apply(Scope::Changes).unwrap();
    assert_eq!(world.peers().len(), 2);
    assert_eq!((world.index(), drivers_of(&world).len()), (index, 1));
    assert_eq!(world.tunnel.unfinished(), None);
    world.apply(Scope::Restart).unwrap();
    assert_eq!(drivers_of(&world).len(), 1);
    world.tunnel.stop().unwrap();
    assert!(!world.exists());
    assert_eq!(drivers_of(&world), Vec::<String>::new());
}

#[test]
#[ignore = "changes interfaces"]
fn a_missing_kernel_module_is_noticed_and_never_replaced_by_a_driver() {
    let world = World::new();
    assert_eq!(supports(protocol()), Ok(true));
    world.without_kernel_support("ip link add dev wgp");
    assert_eq!(supports(protocol()), Ok(false));
    world.refuse_nothing();
    world.without_kernel_support(&format!("dev {} index", world.name));
    let reason = world.fails(Scope::Restart);
    assert!(reason.contains("Unknown device type"), "{reason}");
    assert!(!world.exists());
    assert_eq!(drivers_of(&world), Vec::<String>::new());
}

#[test]
#[ignore = "changes interfaces"]
fn the_other_image_takes_over_what_a_killed_panel_left() {
    let mut world = World::new();
    for carrier in [Carrier::Program, Carrier::Kernel, Carrier::Program] {
        world.change_carrier(carrier);
        world.apply(Scope::Restart).unwrap();
        let count = usize::from(carrier == Carrier::Program);
        assert_eq!((world.peers().len(), drivers_of(&world).len()), (3, count));
    }
}

#[test]
#[ignore = "changes interfaces"]
fn a_driver_that_ended_is_replaced() {
    let mut world = with_driver();
    world.record_hooks();
    for signal in ["-KILL", "-TERM"] {
        world.apply(Scope::Restart).unwrap();
        world.hooks_that_ran();
        signal_drivers_of(&world, signal);
        let has_noticed = (0..500).any(|_| {
            sleep(Duration::from_millis(10));
            world.tunnel.unfinished() == Some(Scope::Restart)
        });
        assert!(has_noticed);
        let reason = world.fails(Scope::Changes);
        assert!(reason.contains("driver ended"), "{reason}");
        world.apply(Scope::Restart).unwrap();
        assert_eq!((world.peers().len(), drivers_of(&world).len()), (3, 1));
        assert!(world.hooks_that_ran().ends_with("PostDown PreUp PostUp"));
    }
}

#[test]
#[ignore = "changes interfaces"]
fn a_driver_that_hangs_does_not_outlive_its_tunnel() {
    let world = with_driver();
    signal_drivers_of(&world, "-STOP");
    world.tunnel.stop().unwrap();
    assert!(!world.exists());
    assert_eq!(drivers_of(&world), Vec::<String>::new());
}

#[test]
#[ignore = "changes interfaces"]
fn an_interface_of_someone_else_does_not_get_a_driver() {
    let mut world = World::new();
    world.change_carrier(Carrier::Program);
    run("ip", &["tuntap", "add", "dev", &world.name, "mode", "tun"]);
    assert!(world.apply(Scope::Restart).is_err());
    assert_eq!(drivers_of(&world), Vec::<String>::new());
    assert!(world.exists());
    run("ip", &["link", "delete", "dev", &world.name]);
}

#[test]
#[ignore = "changes interfaces"]
fn every_step_can_be_the_last_1() {
    survive_every_step(WITH_DRIVER, 0, PARTS, &|_| {});
}

#[test]
#[ignore = "changes interfaces"]
fn every_step_can_be_the_last_2() {
    survive_every_step(WITH_DRIVER, 1, PARTS, &|_| {});
}
