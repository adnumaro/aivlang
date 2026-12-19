#include <array>
#include <cstdint>

std::array<int64_t, 9> step(std::array<int64_t, 8> state, int64_t id,
                            int64_t expected, int64_t op, int64_t qty) {
    auto& [available, reserved, shipped, returned, version, last_id, last_op, last_qty] = state;
    const auto result = [&](int64_t code) {
        return std::array<int64_t, 9>{available, reserved, shipped, returned,
                                      version, last_id, last_op, last_qty, code};
    };

    if (id <= 0 || expected < 0 || op < 1 || op > 5 || qty < 1 || qty > 1000) {
        return result(10);
    }
    if (id == last_id) {
        const bool retry = op == last_op && qty == last_qty && expected == version - 1;
        return result(retry ? 1 : 11);
    }
    if (id < last_id) return result(12);
    if (expected != version) return result(13);

    const auto transfer = [&](int64_t& source, int64_t& destination) {
        if (source < qty) return result(14);
        source -= qty;
        destination += qty;
        ++version;
        last_id = id;
        last_op = op;
        last_qty = qty;
        return result(0);
    };

    switch (op) {
        case 1: return transfer(available, reserved);
        case 2: return transfer(reserved, available);
        case 3: return transfer(reserved, shipped);
        case 4: return transfer(shipped, returned);
        case 5: return transfer(returned, available);
        default: return result(10);
    }
}
