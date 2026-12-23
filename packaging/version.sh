#!/bin/bash
# Numéro de version, écrit à un seul endroit : Cargo.toml.
sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$(dirname "$(readlink -f "$0")")/../Cargo.toml"
