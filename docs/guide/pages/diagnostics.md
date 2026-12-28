# Diagnostics

Every error message of the Kit begins with a code. This page lists them all, with the explanation that `aivk teach --error CODE` prints in version {{version}}.

The message itself says more than the explanation. It has the place, the names of your program and often a line to write. Read it first, and come here when it is not enough.

The explanations are short because agents read them while they work. They call a function an *equation*, and the person who decides about permissions the *operator*.

## Syntax

How the source is written: lines, names, calls, chains and patterns.

@diagnostics P0

## Types

Values, results, rows that are missing and types that belong to a module.

@diagnostics T

## Effects

What a function does, compared with what its header and its module allow.

@diagnostics E

## Projects and modules

The file `aiv.toml`, and what the form of a module says about its imports, exports and calls.

@diagnostics A

## Parameters and purpose of a function

The tables `inputs` and `intent`, the search for functions and the entry of a transaction.

@diagnostics D0

## Pages

What `aivk judge` refuses in a [page](judging-a-page.md), and what [`aivk walk`](walking-through-a-site.md) finds in a service.

@diagnostics Y

## Editing

Tickets, new bodies and repairs.

@diagnostics C F

## Values that are used once

The module [aiv/protocol](aiv-protocol.md).

@diagnostics L

## Decisions

Decisions from a table, the comparison of two versions and cases for a rule.

@diagnostics G W K

## Requirements

Problems with the file, and the findings of `aivk advise` about identity, publications and documents.

@diagnostics S0 SPEC RD ID PUB DOC

## Contracts with outside services

Forms, seals, recordings and signatures.

@diagnostics U

## Calls to outside services

The table `outbound`, the recorded replies and the delivery queue.

@diagnostics N1 N2 Q

## Services

Routes, queries, fields that a reader may see, the pages of a site and the files under `infra`.

@diagnostics H I0

## Storage and access

Encryption, the database, the keys, the readers and the search for private names.

@diagnostics P4

## Records of an operator

`aivk evidence` writes down the state of a project for the person who runs it, and checks a file that it wrote before.

@diagnostics V

## Other targets

Clients in the browser, and programs for Linux ARM64.

@diagnostics J N0

## Packages

The Gleam and Elixir packages that Aiv can use.

@diagnostics X

## Building, running and files

Erlang, the program while it runs, the functions that move amounts, and the files of a project.

@diagnostics B R0 IO
