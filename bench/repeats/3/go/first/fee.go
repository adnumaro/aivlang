package main

func fee(km, items, priority int64) int64 {
	if km < 0 || km > 500 || items < 1 || items > 50 || priority < 0 || priority > 1 {
		return -1
	}

	subtotal := int64(275)
	if km > 5 {
		subtotal += (km - 5) * 12
	}
	if items > 3 {
		subtotal += (items - 3) * 35
	}
	if subtotal > 2200 {
		subtotal = 2200
	}
	return subtotal + priority*150
}
