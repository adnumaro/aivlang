#include <array>
#include <chrono>
#include <iostream>
#include <thread>
#include <vector>
#include "fee.cpp"
#include "ledger.cpp"

using Row = std::array<int64_t,12>;
static auto transition(const Row& r) {
    return step({r[0],r[1],r[2],r[3],r[4],r[5],r[6],r[7]}, r[8],r[9],r[10],r[11]);
}

int main(int argc, char **argv) {
    if (argc != 5) return 2;
    bool simple = std::string(argv[1]) == "fee";
    int count = std::stoi(argv[2]), workers = std::stoi(argv[3]), samples = std::stoi(argv[4]);
    std::vector<Row> data;
    Row row{};
    while (std::cin >> row[0]) {
        for (int j=1; j<(simple ? 3 : 12); ++j) if (!(std::cin >> row[j])) return 2;
        data.push_back(row);
    }
    if (count == 0) {
        for (auto& r : data) {
            if (simple) std::cout << fee(r[0], r[1], r[2]);
            else for (auto field : transition(r)) std::cout << field << ' ';
            std::cout << '\n';
        }
        return 0;
    }
    for (int sample=0; sample<=samples; ++sample) {
        const auto start = std::chrono::steady_clock::now();
        std::vector<std::thread> threads;
        std::vector<int64_t> sums(workers);
        for (int w=0; w<workers; ++w) threads.emplace_back([&,w] {
            int64_t total = 0;
            for (int i=count/workers*w; i<count/workers*(w+1); ++i) {
                auto& r = data[i & (data.size()-1)];
                if (simple) total += fee(r[0],r[1],r[2]);
                else {
                    auto out = transition(r);
                    for (int k=0;k<9;++k) total += (k+1)*out[k];
                }
            }
            sums[w] = total;
        });
        for (auto& t : threads) t.join();
        int64_t total = 0;
        for (auto n : sums) total += n;
        auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(
                    std::chrono::steady_clock::now()-start).count();
        std::cout << ns << ' ' << total << '\n';
    }
}
