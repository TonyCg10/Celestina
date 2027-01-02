//! A private system bus with every fake service and a mounted USB stick, for
//! looking at the menus in a nest: prints its address, runs until stdin closes.

use std::io::{Read, Write};

use celestina_fake_system as fakes;

fn main() {
    let mut services = fakes::Services::all();
    services.udisks = true;
    let system = fakes::FakeSystem::start("demo-bus", services).expect("the fake bus");
    let mut stick = fakes::FakeDrive::usb_stick();
    stick.volumes[0].label = "FOTOS";
    stick.volumes[0].mounted_at = Some("/run/media/demo/FOTOS");
    system.udisks_add_drive(stick).ok();
    let mut out = std::io::stdout();
    writeln!(out, "{}", system.address())
        .and_then(|()| out.flush())
        .expect("stdout");
    let mut rest = Vec::new();
    std::io::stdin().read_to_end(&mut rest).ok();
}
