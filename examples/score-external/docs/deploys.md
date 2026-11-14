# Deploys

Every change reaches production through the release train, which leaves at 10:00 and 15:00 on working days. A change misses the train if its checks are still running when the train leaves.

Hotfixes can skip the train. They need approval from the on-call lead and a second reviewer, and they must still pass the smoke tests.

Rollbacks use the previous build, which is kept for seven days. Run `ship rollback <service>` and confirm the build number it prints.

Feature flags are the preferred way to turn off a broken feature. A flag change takes effect within one minute and does not need a deploy.
