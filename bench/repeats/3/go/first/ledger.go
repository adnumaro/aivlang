package main

func step(state [8]int64, id, expected, op, qty int64) [9]int64 {
	const (
		available = iota
		reserved
		shipped
		returned
		version
		lastID
		lastOp
		lastQty
		outcome
	)

	var result [9]int64
	copy(result[:8], state[:])

	switch {
	case id <= 0 || expected < 0 || op < 1 || op > 5 || qty < 1 || qty > 1000:
		result[outcome] = 10
		return result
	case id == state[lastID]:
		if op == state[lastOp] && qty == state[lastQty] && expected == state[version]-1 {
			result[outcome] = 1
		} else {
			result[outcome] = 11
		}
		return result
	case id < state[lastID]:
		result[outcome] = 12
		return result
	case expected != state[version]:
		result[outcome] = 13
		return result
	}

	var source, destination int
	switch op {
	case 1:
		source, destination = available, reserved
	case 2:
		source, destination = reserved, available
	case 3:
		source, destination = reserved, shipped
	case 4:
		source, destination = shipped, returned
	case 5:
		source, destination = returned, available
	}

	if state[source] < qty {
		result[outcome] = 14
		return result
	}

	result[source] -= qty
	result[destination] += qty
	result[version]++
	result[lastID], result[lastOp], result[lastQty] = id, op, qty
	return result
}
