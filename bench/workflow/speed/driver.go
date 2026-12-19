package main

import (
	"bufio"
	"fmt"
	"os"
	"slices"
	"time"
)

var invoke = run

func main() {
	in := bufio.NewReader(os.Stdin)
	out := bufio.NewWriter(os.Stdout)
	defer out.Flush()
	for {
		var n, count int
		if _, err := fmt.Fscan(in, &n, &count); err != nil {
			return
		}
		events := make([][8]int64, n)
		expected := make([][5]int64, n)
		for i := range events {
			for j := range events[i] {
				if _, err := fmt.Fscan(in, &events[i][j]); err != nil {
					panic(err)
				}
			}
		}
		for i := range expected {
			for j := range expected[i] {
				if _, err := fmt.Fscan(in, &expected[i][j]); err != nil {
					panic(err)
				}
			}
		}
		for i := 0; i < count; i++ {
			batch := slices.Clone(events)
			start := time.Now()
			results := invoke(batch)
			elapsed := time.Since(start)
			if !slices.Equal(results, expected) {
				panic("observation mismatch")
			}
			var digest int64
			for _, row := range results {
				for _, v := range row {
					digest = (digest*6449 + v + 1000000007) % 1000000007
				}
			}
			fmt.Fprintln(out, elapsed.Nanoseconds(), digest)
		}
	}
}
