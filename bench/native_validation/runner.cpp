#include <transition.hpp>
#include <algorithm>
#include <array>
#include <cstdint>
#include <iostream>
#include <type_traits>

using Word = std::int64_t;
using Step = bool (*)(const Word *, Word *) noexcept;
static_assert(std::is_same_v<decltype(&aiv_step), Step>);
static_assert(std::is_same_v<decltype(aiv_input_count), const std::size_t>);
static_assert(std::is_same_v<decltype(aiv_output_count), const std::size_t>);
static_assert(aiv_input_count == INPUT_COUNT && aiv_output_count == OUTPUT_COUNT);
static_assert(aiv_input_count >= aiv_output_count);

int main() {
    // Guard words surround each region. A failed operation must preserve every word.
    std::array<Word, aiv_input_count + 2> input{};
    std::array<Word, aiv_output_count + 2> output{};
    input.front() = -1234;
    input.back() = 5678;
    for (std::size_t row = 1; std::cin >> input[1]; ++row) {
        for (std::size_t i = 2; i <= aiv_input_count; ++i)
            if (!(std::cin >> input[i])) return 2;
        for (std::size_t i = 0; i < output.size(); ++i)
            output[i] = -9731 - static_cast<Word>(i);

        const auto before = input;
        const auto dirty = output;
        const bool ok = aiv_step(input.data() + 1, output.data() + 1);
        if (input != before || output.front() != dirty.front() ||
            output.back() != dirty.back() || (!ok && output != dirty)) {
            std::cerr << "Buffer contract failed at row " << row << '\n';
            return 3;
        }

        // Try every overlapping offset, including in == out. Check all words
        // outside the destination too, and the complete buffer on overflow.
        constexpr auto offset = aiv_output_count;
        for (std::size_t dst = 1; dst < offset + aiv_input_count; ++dst) {
            std::array<Word, aiv_input_count + 2 * aiv_output_count> buf{};
            buf.fill(-7234);
            std::copy_n(before.begin() + 1, aiv_input_count, buf.begin() + offset);
            auto wanted = buf;
            if (ok)
                std::copy_n(output.begin() + 1, aiv_output_count, wanted.begin() + dst);
            const bool alias_ok = aiv_step(buf.data() + offset, buf.data() + dst);
            if (alias_ok != ok || buf != wanted) {
                std::cerr << "Alias contract failed at row " << row << ", dst " << dst << '\n';
                return 4;
            }
        }
        if (!ok) {
            std::cout << "overflow\n";
            continue;
        }
        for (std::size_t i = 1; i <= aiv_output_count; ++i)
            std::cout << output[i] << (i == aiv_output_count ? '\n' : ' ');
    }
    return std::cin.eof() ? 0 : 4;
}
