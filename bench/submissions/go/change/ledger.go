package main

func step(state [8]int64, id, expected, op, qty int64) [9]int64 {
	var result [9]int64
	copy(result[:], state[:])

	switch {
	case id <= 0 || expected < 0 || op < 1 || op > 6 || qty < 1 || qty > 1000:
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
	case op == 6 && qty%3 != 0:
		result[8] = 15
		return result
	}

	var from, to int64
	switch op {
	case 1:
		from, to = 0, 1
	case 2:
		from, to = 1, 0
	case 3:
		from, to = 1, 2
	case 4:
		from, to = 2, 3
	case 5:
		from, to = 3, 0
	case 6:
		from, to = 0, 2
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
