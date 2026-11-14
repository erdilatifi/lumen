# Backups

The main database is backed up every hour. Hourly backups are kept for two days, and one backup per day is kept for thirty-five days.

Backups are encrypted with a key that lives in the hardware security module, not on the database hosts.

A restore drill runs on the first Monday of each month. The drill restores last night's backup into a scratch environment and checks that row counts match within one percent.

To restore a single table, ask the data team. Restoring the whole database requires approval from two engineering managers.
