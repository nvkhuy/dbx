#!/bin/sh
# Runs automatically on first PostgreSQL volume initialization.
set -eu
APPLY_SEEDS=1 sh /opt/dbx/migrate.sh
