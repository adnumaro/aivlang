# aivk commands

This page lists every command of the Kit. The text and the options come from `aivk` itself, version {{version}}. For an introduction with examples, read the guides that start with [Introduction to the Kit](introduction-to-the-kit.md).

`PATH` or `PROJECT` is the folder with `aiv.toml`. Most commands use the current folder if you leave it out. `aivk COMMAND --help` prints the same help.

## Creating, checking and running

@commands new check run build single inspect

## Learning

@commands teach describe discover context focus

## Editing

@commands ticket fill compose skeleton repair impact

## Decisions and requirements

@commands decide witness check-rule advise reading derive protocol

## Contracts

@commands form contract

## Services on PostgreSQL

These commands need a Kit that was built for services, which is what `just build` does.

@commands dev serve bundle deploy audit migrate grants provision dispatch evidence

## Several databases

@commands placement rebalance repartition

## Packages and other sources

@commands prepare generate check-gleam check-private
