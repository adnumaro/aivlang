package main

import (
	"bufio"
	"fmt"
	"os"
	"strconv"
	"strings"
	"time"
)

func transition(r *[12]int64) [9]int64 {
	return step([8]int64(r[:8]), r[8], r[9], r[10], r[11])
}
func main() {
	simple := os.Args[1] == "fee"
	count, _ := strconv.Atoi(os.Args[2])
	workers, _ := strconv.Atoi(os.Args[3])
	samples, _ := strconv.Atoi(os.Args[4])
	var data [][12]int64
	lines := bufio.NewScanner(os.Stdin)
	for lines.Scan() {
		var r [12]int64
		for i, s := range strings.Fields(lines.Text()) {
			v, err := strconv.ParseInt(s, 10, 64)
			if err != nil {
				panic(err)
			}
			r[i] = v
		}
		data = append(data, r)
	}
	if err := lines.Err(); err != nil {
		panic(err)
	}
	if count == 0 {
		for i := range data {
			r := &data[i]
			if simple {
				fmt.Println(fee(r[0], r[1], r[2]))
			} else {
				for _, v := range transition(r) {
					fmt.Print(v, " ")
				}
				fmt.Println()
			}
		}
		return
	}
	for sample := 0; sample <= samples; sample++ {
		start := time.Now()
		sums := make(chan int64, workers)
		for w := 0; w < workers; w++ {
			go func(w int) {
				var total int64
				for i := count / workers * w; i < count/workers*(w+1); i++ {
					r := &data[i&(len(data)-1)]
					if simple {
						total += fee(r[0], r[1], r[2])
					} else {
						for k, v := range transition(r) {
							total += int64(k+1) * v
						}
					}
				}
				sums <- total
			}(w)
		}
		var total int64
		for w := 0; w < workers; w++ {
			total += <-sums
		}
		fmt.Println(time.Since(start).Nanoseconds(), total)
	}
}
