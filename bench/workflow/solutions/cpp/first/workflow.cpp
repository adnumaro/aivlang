#include <array>
#include <cstdint>
#include <map>
#include <set>
#include <utility>
#include <vector>

using std::int64_t;

namespace {
using Event = std::array<int64_t, 8>;
using Observation = std::array<int64_t, 5>;

struct Node {
    int64_t delta;
    int64_t successor;
};

struct Publication {
    int64_t version = 0;
    int64_t score = 0;
    int64_t count = 0;
};

struct Receipt {
    Event event;
    Observation result;
};

struct Project {
    int64_t version = 0;
    Publication published;
    std::set<int64_t> editors;
    std::map<int64_t, Node> nodes;
    std::map<std::pair<int64_t, int64_t>, Receipt> receipts;

    Observation observe(int64_t code) const {
        return {code, version, published.version, published.score, published.count};
    }

    Observation apply(const Event& event) {
        const auto& [project, actor, request, op, a, b, c, expected] = event;
        if (op == 5) return observe(0);

        const bool editable = (op == 2 || op == 3) && editors.contains(actor);
        if (actor != 1 && !editable) return observe(10);

        const auto key = std::pair{actor, request};
        if (auto it = receipts.find(key); it != receipts.end()) {
            return it->second.event == event ? it->second.result : observe(11);
        }
        if (expected != version) return observe(12);

        switch (op) {
        case 1:
            if (b == 1) editors.insert(a);
            else editors.erase(a);
            break;
        case 2:
            nodes.insert_or_assign(a, Node{b, c});
            break;
        case 3:
            if (nodes.erase(a) == 0) return observe(13);
            break;
        case 4: {
            Publication snapshot{version + 1, 0, 0};
            std::set<int64_t> visited;
            int64_t id = a;
            while (id != 0) {
                if (!visited.insert(id).second) return observe(14);
                auto it = nodes.find(id);
                if (it == nodes.end()) return observe(13);
                snapshot.score += it->second.delta;
                ++snapshot.count;
                id = it->second.successor;
            }
            published = snapshot;
            break;
        }
        }

        ++version;
        const auto result = observe(0);
        receipts.emplace(key, Receipt{event, result});
        return result;
    }
};
}

std::vector<std::array<int64_t, 5>> run(std::vector<std::array<int64_t, 8>> events) {
    std::map<int64_t, Project> projects;
    std::vector<Observation> results;
    results.reserve(events.size());
    for (const auto& event : events) {
        const auto id = event[0];
        if (auto it = projects.find(id); it != projects.end()) {
            results.push_back(it->second.apply(event));
        } else {
            Project fresh;
            results.push_back(fresh.apply(event));
            if (fresh.version != 0) projects.emplace(id, std::move(fresh));
        }
    }
    return results;
}
