#include <array>
#include <cstdint>
#include <cstdlib>
#include "ledger.hpp"

static_assert(aiv_input_count == 12 && aiv_output_count == 9);

std::array<std::int64_t, 9> step(std::array<std::int64_t, 8> state, std::int64_t id,
                                 std::int64_t expected, std::int64_t op, std::int64_t qty) {
    const std::int64_t in[] = {state[0], state[1], state[2], state[3], state[4],
                               state[5], state[6], state[7], id, expected, op, qty};
    std::array<std::int64_t, 9> out{};
    if (!aiv_step(in, out.data())) std::abort();
    return out;
}
