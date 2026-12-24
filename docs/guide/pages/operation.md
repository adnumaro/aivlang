# Operation

These assumptions are about services that run for real people. So far, services in Aiv have run only in tests and examples.

## Deliveries work with a real provider

**What we assume.** The [queue of deliveries](delivery-and-recovery.md) keeps its promises with a service that we do not control.

**Why we think so.** We tested it with a server whose answers get lost, and we stopped our own process at bad moments too.

**What we have seen so far.** Those tests pass. The server was ours and ran on the same machine. Small console programs have called public services on the internet, but without the queue.

**What would settle it.** A provider with a test account, real failures of the network and a comparison between its list of charges and ours.

## A service stays fast with many users

**What we assume.** A service answers quickly enough for an ordinary product when many people use it at once.

**Why we think so.** Changes in different projects do not wait for each other.

**What we have seen so far.** We measured short periods on one computer, with an earlier version of the PostgreSQL client. We have not repeated most of those measurements with the current one, and we have none over a real network or for days.

**What would settle it.** A goal for each kind of request, and a test that keeps the load for hours on separate machines.
