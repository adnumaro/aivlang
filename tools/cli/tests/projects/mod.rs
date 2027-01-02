//! Cargo exposes the Kit path only to integration targets. Keep the fixtures in
//! a dev dependency so every target can use the same compiled implementation.
#![allow(dead_code, unused_imports)]
pub use aiv_test_support::*;
use std::path::Path;

pub const KIT: &str = env!("CARGO_BIN_EXE_aivk");

#[track_caller]
pub fn fill(root: &Path, form: &str, values: &[&str]) {
    aiv_test_support::fill(KIT, root, form, values)
}

#[track_caller]
pub fn command(root: &Path, line: &str) {
    aiv_test_support::command(KIT, root, line)
}

#[track_caller]
pub fn listing(root: &Path, form: &str) -> String {
    aiv_test_support::listing(KIT, root, form)
}

#[track_caller]
pub fn refill(root: &Path, form: &str, listing: &str) {
    aiv_test_support::refill(KIT, root, form, listing)
}

#[track_caller]
pub fn acting(root: &Path) {
    aiv_test_support::acting(KIT, root)
}

#[track_caller]
pub fn adding(root: &Path) {
    aiv_test_support::adding(KIT, root)
}

#[track_caller]
pub fn public(root: &Path) {
    aiv_test_support::public(KIT, root)
}

#[track_caller]
pub fn published(root: &Path) {
    aiv_test_support::published(KIT, root)
}

#[track_caller]
pub fn desk(root: &Path) {
    aiv_test_support::desk(KIT, root)
}

pub fn reuse_compiler(command: &mut std::process::Command) {
    if command.get_program() == KIT {
        aiv_test_support::reuse_compiler(command);
    }
}

// Neither the callbacks nor the booking rule check a deadline. The state the
// host gives them must already account for it. No client can request expiry.
pub fn seats(root: &Path) {
    edit(root, "src/domain.aivl", "Acting(role Role)", r#"Acting(role Role)
SeatState = Held | Available | Confirmed
Seat(shop shop.Key, state SeatState, ends Result(Int, Nil), note String)
Booking(until Int, note String)
"#);
    std::fs::write(root.join("src/seat.aivl"), r#"main next Seat = next.state == Held || next.ends == Error(Nil)

confirm old Seat =
  old.state == Held -> Ok(Seat(..old, state: Confirmed))
  _ -> Error("not_held")

refuse old Seat =
  old.state == Held -> Ok(Seat(..old, state: Available, ends: Error(Nil)))
  _ -> Error("not_held")

book input Booking old Seat =
  old.state == Available -> Ok(Seat(..old, state: Held, ends: Ok(input.until), note: input.note))
  _ -> Error("not_available")

renew input Booking old Seat =
  old.state == Held -> Ok(Seat(..old, ends: Ok(input.until), note: input.note))
  _ -> Error("not_held")
"#).unwrap();
    fill(root, "modules/seat", &[
        "exports=main,book,confirm,refuse,renew", "imports=domain", "calls=none",
        "grants=none", "advisories=strict",
    ]);
    fill(root, "access/seat", &[
        "publish.field=none", "publish.minimum=none", "sql.plaintext=none",
        "share.by=none", "within.field=shop", "name.field=none", "write.by=editor",
        "public.when=none", "about.whom=nobody", "shop=editor", "state=editor",
        "ends=editor", "note=editor", "deadline.at=state.Held,ends,Available",
    ]);
    fill(root, "web/seats", &[
        "record=seat", "list=true", "first=oldest", "owned=none", "create=none",
        "update=book seat.book, confirm seat.confirm, refuse seat.refuse, renew seat.renew",
    ]);
}
