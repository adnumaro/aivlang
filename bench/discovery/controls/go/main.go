package main

import (
	"encoding/json"
	"os"
)

type Crate struct {
	Length, Width, Height, Mass int
	Fragile                     bool
}
type Limits struct{ MaxMass, MaxSide, MaxGirth, FlatEdge int }
type Pallet struct {
	Length, Width, Height, Mass int
	Fragile                     bool
}

func main() {
	d, e := json.NewDecoder(os.Stdin), json.NewEncoder(os.Stdout)
	for {
		var r struct {
			X, Y, Z, Mass, Load, Side, Wrap, Flat int
			Fragile                               bool
		}
		if d.Decode(&r) != nil {
			return
		}
		c := Crate{r.X, r.Y, r.Z, r.Mass, r.Fragile}
		l := Limits{r.Load, r.Side, r.Wrap, r.Flat}
		if e.Encode(map[string]string{"result": route(c, l)}) != nil {
			panic("frame")
		}
	}
}

func route(crate Crate, limits Limits) string {
	if crate.Mass > limits.MaxMass {
		return "freight"
	}
	if crate.Fragile {
		return "manual"
	}
	return "standard"
}
