#include <chrono>
#include <iostream>
#include <utility>
#include "workflow.cpp"

// Keep the target opaque to the optimizer across identical runs.
static auto (*volatile invoke)(std::vector<Event>) = &run;

int main() {
    using Clock = std::chrono::steady_clock;
    int n, count;
    while (std::cin >> n >> count) {
        std::vector<Event> events(n);
        std::vector<Observation> expected(n);
        for (auto& row : events) for (auto& v : row) std::cin >> v;
        for (auto& row : expected) for (auto& v : row) std::cin >> v;
        if (!std::cin) return 2;
        for (int i = 0; i < count; ++i) {
            auto batch = events;
            auto start = Clock::now();
            auto out = invoke(std::move(batch));
            auto elapsed = Clock::now() - start;
            if (out != expected) return 3;
            int64_t digest = 0;
            for (const auto& row : out) for (auto v : row)
                digest = (digest * 6449 + v + 1000000007) % 1000000007;
            std::cout << std::chrono::duration_cast<std::chrono::nanoseconds>(elapsed).count()
                      << ' ' << digest << '\n';
        }
    }
}
