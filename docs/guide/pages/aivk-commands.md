# aivk commands

This page lists every command of the Kit that `just build` makes. The Kit for [Linux ARM64](linux-arm64.md#the-same-answer-on-both) has one more, `aivk check-targets`. The text and the options come from `aivk` itself, version {{version}}. For an introduction with examples, read the guides that start with [Introduction to the Kit](introduction-to-the-kit.md).

`PATH` or `PROJECT` is the folder with `aiv.toml`. Most commands use the current folder if you leave it out. `aivk COMMAND --help` prints the same help.

## Creating, checking and running

@commands new check run judge walk compare build single inspect

## Learning

@commands teach describe discover context focus

## Editing

@commands ticket fill compose skeleton repair impact

## Decisions and requirements

@commands decide witness check-rule advise reading derive protocol

## Contracts

@commands form contract

## Services on PostgreSQL

These commands need a Kit that was built for services, which is what `just build` does. The address of the database, the authority of its certificate and [the key exchange](deployment.md#the-connection-to-the-database) are not among their options. They come in the environment.

For a kind with a [state that ends](several-kinds.md#when-a-state-ends), `aivk people expire` stores a page of ends under the active rules.

@commands dev serve bundle deploy audit migrate grants people provision dispatch evidence

## Several databases

These commands are for a service that [divides its records among several servers](deployment.md#several-databases), and for dividing one large record into [documents](lists-and-documents.md#documents-with-a-version-of-their-own).

@commands placement rebalance repartition

## Packages and other sources

@commands prepare generate check-gleam check-private
