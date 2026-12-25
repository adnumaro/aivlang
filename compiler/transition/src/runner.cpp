// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

#include "step.hpp"
#include <cctype>
#include <iostream>
#include <sstream>
#include <string>

int main() {
    std::ios::sync_with_stdio(false);
    std::string line;
    while (std::getline(std::cin, line)) {
        std::istringstream input(line);
        std::int64_t row[aiv_input_count], result[aiv_output_count];
        for (auto& field : row) {
            if (!(input >> field)) {
                std::cerr << "R014 · Expected a full row of signed 64-bit integers.\n";
                return 2;
            }
            const auto next = input.peek();
            if (next != std::char_traits<char>::eof() && !std::isspace(static_cast<unsigned char>(next))) {
                std::cerr << "R014 · Separate fields with whitespace.\n";
                return 2;
            }
        }
        input >> std::ws;
        if (!input.eof()) {
            std::cerr << "R014 · Unexpected trailing input.\n";
            return 2;
        }
        if (!aiv_step(row, result)) {
            std::cerr << "N004 · Arithmetic overflow. This row has no result.\n";
            return 3;
        }
        for (std::size_t i = 0; i < aiv_output_count; ++i)
            std::cout << (i ? " " : "") << result[i];
        std::cout << '\n';
    }
    std::cout.flush();
    return std::cin.bad() || !std::cout ? 4 : 0;
}
