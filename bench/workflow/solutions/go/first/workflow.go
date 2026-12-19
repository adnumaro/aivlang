package main

type workflowNode struct {
	delta, next int64
}

type workflowReceipt struct {
	event  [8]int64
	result [5]int64
}

type workflowProject struct {
	version, published, score, count int64
	editors                          map[int64]bool
	nodes                            map[int64]workflowNode
	receipts                         map[[2]int64]workflowReceipt
}

func (p *workflowProject) observe(code int64) [5]int64 {
	return [5]int64{code, p.version, p.published, p.score, p.count}
}

func (p *workflowProject) path(start int64) (score, count, code int64) {
	seen := make(map[int64]bool)
	for id := start; id != 0; {
		if seen[id] {
			return 0, 0, 14
		}
		node, ok := p.nodes[id]
		if !ok {
			return 0, 0, 13
		}
		seen[id] = true
		score += node.delta
		count++
		id = node.next
	}
	return score, count, 0
}

func (p *workflowProject) apply(event [8]int64) [5]int64 {
	actor, request, op := event[1], event[2], event[3]
	a, b, c, expected := event[4], event[5], event[6], event[7]
	if op == 5 {
		return p.observe(0)
	}
	if actor != 1 && (!p.editors[actor] || (op != 2 && op != 3)) {
		return p.observe(10)
	}

	key := [2]int64{actor, request}
	if prior, ok := p.receipts[key]; ok {
		if prior.event != event {
			return p.observe(11)
		}
		return prior.result
	}
	if expected != p.version {
		return p.observe(12)
	}

	switch op {
	case 1:
		if b == 1 {
			p.editors[a] = true
		} else {
			delete(p.editors, a)
		}
	case 2:
		p.nodes[a] = workflowNode{delta: b, next: c}
	case 3:
		if _, ok := p.nodes[a]; !ok {
			return p.observe(13)
		}
		delete(p.nodes, a)
	case 4:
		score, count, code := p.path(a)
		if code != 0 {
			return p.observe(code)
		}
		p.score, p.count, p.published = score, count, p.version+1
	}

	p.version++
	result := p.observe(0)
	p.receipts[key] = workflowReceipt{event: event, result: result}
	return result
}

func run(events [][8]int64) [][5]int64 {
	projects := make(map[int64]*workflowProject)
	results := make([][5]int64, len(events))
	for i, event := range events {
		id := event[0]
		p := projects[id]
		if p == nil {
			p = &workflowProject{
				editors:  make(map[int64]bool),
				nodes:    make(map[int64]workflowNode),
				receipts: make(map[[2]int64]workflowReceipt),
			}
			projects[id] = p
		}
		results[i] = p.apply(event)
	}
	return results
}
