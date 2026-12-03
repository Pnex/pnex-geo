# Deployment

| Topic | Doc |
|---|---|
| Lexicon | `overview.md` §2 |
| Env vars of the Run | `storage.md` §6.1 |
| Start and readiness | `run.md` §3.6 |
| Build machine | `build.md` §3.3 |

## 1. Summary

pnex-geo has two container images: one for the Run and one for the Build. The Run image contains only the `geo` binary. The Build image adds the external tools. The target platforms are Kubernetes, and Docker on a VM. The two platforms use the same images and the same env vars.

## 2. Concepts

- **Run image**: the image of the Run. It contains the static `geo` binary with libpostal and Valhalla linked, and nothing else.
- **Build image**: the Toolbox image of `build.md` §2. It contains `geo`, `osmium-tool`, the Valhalla tools, `imdl`, Node.js, `pelias/acceptance-tests` and the `Taskfile.yml`.
- **Build pool**: the Kubernetes nodes of the Build. They have a large local NVMe and scale to zero between two Builds.
- **Artifact change**: a new value of `GEO_ARTIFACT`, or a new key in the Channel (`storage.md` §3.3).

```mermaid
---
config:
  layout: elk
---
flowchart LR
    src[Dockerfile, one file] --> runimg[Run image]
    src --> buildimg[Build image]
    buildimg --> cron[Weekly Build: CronJob or timer]
    cron --> bucket[(Bucket)]
    bucket --> run[Run: Deployment or container]
    runimg --> run
```

## 3. Operation

### 3.1 Images

One `Dockerfile` with three targets:

| Target | Base | Content | Use |
|---|---|---|---|
| `builder` | Rust image | compile `geo` and libpostal (static link) | not published |
| `run` | `gcr.io/distroless/cc` or `scratch` | `geo` only | Run |
| `build` | Debian slim | `geo`, `osmium-tool`, Valhalla tools, `imdl`, Node.js, `acceptance-tests`, `task` | Build |

- The Run image has no shell and no package manager. Thus it has a small attack surface and a small size.
- The libpostal model is not in the Run image: it is in the Artifact (`overview.md` D42).
- The images are multi-arch (amd64, arm64). CI builds and pushes them for each release tag.

### 3.2 Kubernetes

```mermaid
---
config:
  layout: elk
---
flowchart TD
    cj[CronJob: weekly Build] --> pool[Build pool node]
    pool --> bucket[(Bucket)]
    bucket --> dep[Deployment: Run]
    dep --> svc[Service]
    svc --> ing[Ingress]
    dep --> hpa[HorizontalPodAutoscaler]
```

- **Run**: a `Deployment`.
  - Liveness probe on `/health/live`, readiness probe on `/health/ready`, startup probe with a long limit for the first Cache load.
  - `GEO_CACHE_DIR` on a local volume (`emptyDir` on local SSD). The Cache is a cache: a new pod can start with an empty folder.
  - Memory request = `GEO_CACHE_MEMORY` + 2 GiB (libpostal) + the Pinned parts. Memory limit = request + 10 %.
  - Rolling update with `maxUnavailable: 0`. An Artifact change is a rolling update: the new pods become ready before the old pods stop.
  - S3 credentials in a `Secret`. The other env vars in a `ConfigMap`.
- **Build**: a `CronJob` with `concurrencyPolicy: Forbid`, on the Build pool. The job executes `task build WEEK=<week>`. The work folder is on the local NVMe of the node (`emptyDir`), so it disappears with the pod (`build.md` D40).

### 3.3 Docker on a VM

- **Run**: one container from the Run image, with `--restart unless-stopped`, the env vars in an env file, and a local folder for `GEO_CACHE_DIR`. A `compose.yaml` gives the same configuration.
- **Build**: a systemd timer on a temporary VM starts the Build image with `task build`. The VM stops at the end (`build.md` D28).
- Docker log rotation (`max-size`, `max-file`) is necessary. Otherwise the logs fill the disk.

## 4. Requirements

1. The Run image must contain only `geo` and its runtime libraries.
2. The Run and the Build must use the same `geo` version for one Artifact. The Manifest gives this version, and `geo run` must refuse an Artifact with an incompatible format version.
3. An Artifact change must not stop the service: the new Run must be ready before the old Run stops.
4. Two Builds of one Week must never execute at the same time (`concurrencyPolicy: Forbid`, and the Bucket lock of `build.md`).
5. The Run must write to the disk only in its two folders (`storage.md` §4). The container root file system must be read-only.

## 5. Decisions

- **D44 Two images from one Dockerfile.** A minimal Run image (distroless or scratch) and a Build image with the external tools.
- **D45 Kubernetes and Docker, same images.** The repository delivers a Helm chart: Run as a `Deployment` with probes, Build as a `CronJob` on a node pool that scales to zero. For a VM: a Compose file for the Run and a systemd timer for the Build. The deployment itself (`helm upgrade`, Channel change) is the work of the operator or of the GitOps tool, not of a task in the repository.

## 6. Interfaces

| Folder | Content |
|---|---|
| `Dockerfile` | targets `builder`, `run`, `build` |
| `deploy/helm/geo/` | Helm chart: `Deployment`, `Service`, `HorizontalPodAutoscaler`, `CronJob`, `ConfigMap`. Values: image tag, `GEO_ARTIFACT`, Cache sizes, resources, Build schedule |
| `deploy/compose.yaml` | Run on a VM |
| `deploy/systemd/` | Build timer on a VM |

## 7. Remaining work

- The user must choose the registry and the cluster (provider, node types of the Build pool).
- Static link of libpostal with musl, or glibc with distroless `cc`: test both.
- Measure the start time of a Run pod (Cache mode `disk` and `blocks`) to set the startup probe limit.
- Write the `Dockerfile` and the Helm chart when the Cargo workspace exists. Test the chart with `helm lint` and a `kind` cluster in CI.
