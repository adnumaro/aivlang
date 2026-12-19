// Test-only, ordered partitions. Link the same scheduler to either ledger.
#include <algorithm>
#include <array>
#include <barrier>
#include <cstdint>
#include <iostream>
#include <string_view>
#include <thread>
#include <vector>

using State = std::array<std::int64_t, 8>;
using Reply = std::array<std::int64_t, 9>;
Reply step(State, std::int64_t, std::int64_t, std::int64_t, std::int64_t);

struct Command {
    std::size_t index, account;
    std::int64_t id, expected, op, qty;
};

static void write_row(char kind, std::size_t index, const auto& row) {
    std::cout << kind << ' ' << index;
    for (auto value : row) std::cout << ' ' << value;
    std::cout << '\n';
}

int main(int argc, char** argv) {
    std::ios::sync_with_stdio(false);
    std::cin.tie(nullptr);
    const bool snapshot = argc == 2 && std::string_view(argv[1]) == "--snapshot";
    if (argc != 1 && !snapshot) return 2;
    std::size_t workers, accounts, count;
    if (!(std::cin >> workers >> accounts >> count) ||
        workers < 1 || workers > 8 || accounts < 1 || accounts > 1024 ||
        count < 1 || count > 100000) return 2;
    if (snapshot && (workers != 2 || accounts != 1 || count != 2)) return 2;

    // Keep the unchecked C++ reference well inside its signed integer range.
    std::vector<State> states(accounts);
    for (auto& state : states) {
        for (auto& number : state) {
            if (!(std::cin >> number) || number < 0 || number > 1000000) return 2;
        }
    }
    std::vector<std::vector<Command>> partitions(workers);
    for (std::size_t i = 0; i < count; ++i) {
        Command c{};
        c.index = i;
        if (!(std::cin >> c.account >> c.id >> c.expected >> c.op >> c.qty)
            || c.account >= accounts) return 2;
        partitions[snapshot ? i : c.account % workers].push_back(c);
    }
    std::cin >> std::ws;
    if (!std::cin.eof()) return 2;

    // Allocate before starting any thread. A response slot has one writer.
    // Each account has one writer too, except in snapshot mode where the
    // account is read-only until both workers have finished.
    std::vector<Reply> replies(count);
    std::barrier start(static_cast<std::ptrdiff_t>(workers));
    std::vector<std::thread> threads;
    for (std::size_t w = 0; w < workers; ++w) {
        threads.emplace_back([&, w] {
            start.arrive_and_wait();
            for (const auto& c : partitions[w]) {
                auto& reply = replies[c.index];
                reply = step(states[c.account], c.id, c.expected, c.op, c.qty);
                if (!snapshot) {
                    std::copy_n(reply.begin(), 8, states[c.account].begin());
                }
            }
        });
    }
    for (auto& thread : threads) thread.join();
    if (snapshot) {
        // Deterministic last-writer-wins publication of two stale snapshots.
        // No simultaneous writes or race-dependent scheduling are involved.
        for (const auto& reply : replies) {
            std::copy_n(reply.begin(), 8, states[0].begin());
        }
    }
    for (std::size_t i = 0; i < count; ++i) write_row('R', i, replies[i]);
    for (std::size_t a = 0; a < accounts; ++a) write_row('F', a, states[a]);
    return std::cout ? 0 : 1;
}
