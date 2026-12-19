package main

func step(state [8]int64, id, expected, op, qty int64) [9]int64 {
	var result [9]int64
	copy(result[:8], state[:])

	switch {
	case id <= 0 || expected < 0 || op < 1 || op > 5 || qty < 1 || qty > 1000:
		result[8] = 10
		return result
	case id == state[5]:
		if op == state[6] && qty == state[7] && expected == state[4]-1 {
			result[8] = 1
		} else {
			result[8] = 11
		}
		return result
	case id < state[5]:
		result[8] = 12
		return result
	case expected != state[4]:
		result[8] = 13
		return result
	}

	const (
		available = iota
		reserved
		shipped
		returned
	)
	var from, to int
	switch op {
	case 1:
		from, to = available, reserved
	case 2:
		from, to = reserved, available
	case 3:
		from, to = reserved, shipped
	case 4:
		from, to = shipped, returned
	case 5:
		from, to = returned, available
	}
	if state[from] < qty {
		result[8] = 14
		return result
	}

	result[from] -= qty
	result[to] += qty
	result[4]++
	result[5], result[6], result[7] = id, op, qty
	return result
}
