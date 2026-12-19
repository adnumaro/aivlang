#include <array>
#include <cstdint>

using std::int64_t;

int64_t fee(int64_t km, int64_t items, int64_t priority) {
    if (km < 0 || km > 500 || items < 1 || items > 50 ||
        (priority != 0 && priority != 1)) {
        return -1;
    }

    int64_t subtotal = 275;
    if (km > 5) subtotal += (km - 5) * 12;
    if (items > 3) subtotal += (items - 3) * 35;
    if (subtotal > 2200) subtotal = 2200;
    return subtotal + priority * 150;
}
