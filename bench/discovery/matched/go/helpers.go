package main

func longest(c Crate) int  { return max(c.Length, c.Width, c.Height) }
func shortest(c Crate) int { return min(c.Length, c.Width, c.Height) }
func girth(c Crate) int    { return 2 * (c.Length + c.Width + c.Height - longest(c)) }
func span(c Crate) int     { return longest(c) + girth(c) }
func volume(c Crate) int   { return c.Length * c.Width * c.Height }
