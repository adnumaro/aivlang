pub fn fee(km: i64, items: i64, priority: i64) -> i64 {
    if !(0..=500).contains(&km)
        || !(1..=50).contains(&items)
        || !(0..=1).contains(&priority)
    {
        return -1;
    }

    let subtotal = 275 + 12 * (km - 5).max(0) + 35 * (items - 3).max(0);
    subtotal.min(2200) + 150 * priority
}
