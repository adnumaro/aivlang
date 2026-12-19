#include <array>
#include <cstdint>

std::array<int64_t, 9> step(std::array<int64_t, 8> state, int64_t id,
                            int64_t expected, int64_t op, int64_t qty) {
    std::array<int64_t, 9> result{
        state[0], state[1], state[2], state[3],
        state[4], state[5], state[6], state[7], 0
    };
    auto& [available, reserved, shipped, returned, version,
           last_id, last_op, last_qty, code] = result;

    if (id <= 0 || expected < 0 || op < 1 || op > 5 || qty < 1 || qty > 1000) {
        code = 10;
    } else if (id == last_id) {
        code = (op == last_op && qty == last_qty && expected == version - 1)
                   ? 1 : 11;
    } else if (id < last_id) {
        code = 12;
    } else if (expected != version) {
        code = 13;
    }
    if (code != 0) return result;

    auto transfer = [qty](int64_t& source, int64_t& destination) -> int64_t {
        if (source < qty) return 14;
        source -= qty;
        destination += qty;
        return 0;
    };

    switch (op) {
        case 1: code = transfer(available, reserved); break;
        case 2: code = transfer(reserved, available); break;
        case 3: code = transfer(reserved, shipped); break;
        case 4: code = transfer(shipped, returned); break;
        case 5: code = transfer(returned, available); break;
    }
    if (code != 0) return result;

    ++version;
    last_id = id;
    last_op = op;
    last_qty = qty;
    return result;
}
