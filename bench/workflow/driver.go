package main

import (
	"bufio"
	"fmt"
	"os"
)

func main() {
	in := bufio.NewReader(os.Stdin)
	out := bufio.NewWriter(os.Stdout)
	defer out.Flush()
	for {
		var n int
		if _, err := fmt.Fscan(in, &n); err != nil {
			return
		}
		events := make([][8]int64, n)
		for i := range events {
			for j := range events[i] {
				if _, err := fmt.Fscan(in, &events[i][j]); err != nil {
					panic(err)
				}
			}
		}
		results := run(events)
		if len(results) != n {
			panic("output length")
		}
		for _, r := range results {
			fmt.Fprintln(out, r[0], r[1], r[2], r[3], r[4])
		}
	}
}
