#include <array>
#include <cstdint>

using std::int64_t;

std::array<int64_t, 9> step(std::array<int64_t, 8> state, int64_t id,
                            int64_t expected, int64_t op, int64_t qty) {
    auto& [available, reserved, shipped, returned, version, last_id, last_op, last_qty] = state;
    const auto result = [&state](int64_t code) -> std::array<int64_t, 9> {
        return {state[0], state[1], state[2], state[3], state[4],
                state[5], state[6], state[7], code};
    };

    if (id <= 0 || expected < 0 || op < 1 || op > 6 || qty < 1 || qty > 1000) {
        return result(10);
    }
    if (id == last_id) {
        if (op == last_op && qty == last_qty && expected == version - 1) {
            return result(1);
        }
        return result(11);
    }
    if (id < last_id) return result(12);
    if (expected != version) return result(13);

    switch (op) {
        case 1:
            if (available < qty) return result(14);
            available -= qty;
            reserved += qty;
            break;
        case 2:
            if (reserved < qty) return result(14);
            reserved -= qty;
            available += qty;
            break;
        case 3:
            if (reserved < qty) return result(14);
            reserved -= qty;
            shipped += qty;
            break;
        case 4:
            if (shipped < qty) return result(14);
            shipped -= qty;
            returned += qty;
            break;
        case 5:
            if (returned < qty) return result(14);
            returned -= qty;
            available += qty;
            break;
        case 6:
            if (qty % 3 != 0) return result(15);
            if (available < qty) return result(14);
            available -= qty;
            shipped += qty;
            break;
    }

    ++version;
    last_id = id;
    last_op = op;
    last_qty = qty;
    return result(0);
}
