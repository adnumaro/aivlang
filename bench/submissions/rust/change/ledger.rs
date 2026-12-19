pub fn step(state: [i64; 8], id: i64, expected: i64, op: i64, qty: i64) -> [i64; 9] {
    let [available, reserved, shipped, returned, version, last_id, last_op, last_qty] = state;
    let unchanged = |code| {
        [available, reserved, shipped, returned, version, last_id, last_op, last_qty, code]
    };

    if id <= 0 || expected < 0 || !(1..=6).contains(&op) || !(1..=1000).contains(&qty) {
        return unchanged(10);
    }
    if id == last_id {
        let retry = op == last_op && qty == last_qty && expected == version - 1;
        return unchanged(if retry { 1 } else { 11 });
    }
    if id < last_id {
        return unchanged(12);
    }
    if expected != version {
        return unchanged(13);
    }
    if op == 6 && qty % 3 != 0 {
        return unchanged(15);
    }

    let (a, r, s, t) = match op {
        1 if available >= qty => (available - qty, reserved + qty, shipped, returned),
        2 if reserved >= qty => (available + qty, reserved - qty, shipped, returned),
        3 if reserved >= qty => (available, reserved - qty, shipped + qty, returned),
        4 if shipped >= qty => (available, reserved, shipped - qty, returned + qty),
        5 if returned >= qty => (available + qty, reserved, shipped, returned - qty),
        6 if available >= qty => (available - qty, reserved, shipped + qty, returned),
        _ => return unchanged(14),
    };

    [a, r, s, t, version + 1, id, op, qty, 0]
}
