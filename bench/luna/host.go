package main

import (
	"encoding/json"
	"os"
)

func main() {
	input, output := json.NewDecoder(os.Stdin), json.NewEncoder(os.Stdout)
	for {
		var req map[string]any
		if input.Decode(&req) != nil {
			return
		}
		if err := output.Encode(decide(req)); err != nil {
			panic(err)
		}
	}
}
