# Upgrading

A new version may change the layout of the database. Lumen copies it first, see [upgrades of the database](operations.md#upgrades-of-the-database). Make your own [backup](operations.md#backup) as well: it also holds the indexes and secrets.

## Docker

Use the release version as the tag, not `latest`, so that an upgrade happens only when you change the tag. Give both volumes a name, or a new container starts with an empty data directory:

```sh
docker run -p 127.0.0.1:7700:7700 -v lumen-data:/data -v lumen-models:/models ghcr.io/erdilatifi/lumen:<version>
```

To upgrade:

1. Stop the container.
2. Copy the data volume: `docker run --rm -v lumen-data:/data -v "$PWD":/copy busybox tar czf /copy/lumen-data.tgz -C /data .`
3. Start the new tag with the same volumes.

To go back, restore the copy into an empty volume and start the old tag. A database that a newer version has used is refused by an older one.

If you started the container before with no name for `/data`, the data is in a volume with a long random name. `docker inspect <container>` shows it under `Mounts`.

## Your own server

The install script takes a fixed version from `LUMEN_VERSION`. A Python install takes `lumen-verify==<version>`. Stop the server, make a backup, install the new version and start it again.
