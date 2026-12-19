#include <iostream>
#include <array>
#include <vector>
#include <cstdint>
#include "workflow.cpp"
int main() {
    int n;
    while (std::cin >> n) {
        std::vector<std::array<int64_t,8>> batch(n);
        for (auto& row : batch) for (auto& x : row) std::cin >> x;
        auto out = run(batch);
        if (out.size() != batch.size()) return 2;
        for (auto row : out) {
            for (auto v : row) std::cout << v << ' ';
            std::cout << '\n';
        }
    }
}
