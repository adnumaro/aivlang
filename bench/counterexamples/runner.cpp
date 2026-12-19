#include <cstddef>
#include <cstdint>
#include <cstring>
#include <iostream>
#include <iterator>
#include <limits>
#include <vector>

using Step = bool (*)(const std::int64_t*, std::int64_t*) noexcept;
struct Program {
    std::size_t inputs, outputs;
    Step standard, compact;
};

// The generated file includes each unmodified header in its own namespace.
#include "cases.hpp"

int main() {
    std::ios::sync_with_stdio(false);
    std::size_t index, state;
    while (std::cin >> index >> state) {
        if (index >= std::size(programs)) return 1;
        const auto& p = programs[index];
        if (state + 1 != p.outputs) return 2;
        std::vector<std::int64_t> row(p.inputs);
        for (auto& field : row) {
            if (!(std::cin >> field)) return 3;
        }
        for (auto step : {p.standard, p.compact}) {
            // A missing store must fail even when the expected field is zero.
            std::vector<std::int64_t> result(p.outputs, std::numeric_limits<std::int64_t>::min());
            if (!step(row.data(), result.data())) {
                std::cout << "overflow\n";
                continue;
            }
            for (std::size_t i = 0; i < p.outputs; ++i)
                std::cout << (i ? " " : "") << result[i];
            std::cout << '\n';
        }
    }
    return std::cin.eof() && std::cout ? 0 : 4;
}
