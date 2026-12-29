#!/usr/bin/env sh
set -eu

usage() {
    cat <<'EOF'
Usage: scripts/flash.sh <mobile_node|base_station> [port]

Build and flash one board:
  mobile_node   device-mobile-node   /dev/ttyUSB0
  base_station  device-base-station  /dev/ttyUSB1

Aliases: tag = mobile_node, anchor = base_station.

On the host, the script runs the build and flash inside the starlight Docker
image, mounting the checkout at /work and passing the selected serial device.
Set STARLIGHT_IMAGE to override the image.
EOF
}

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
    usage >&2
    exit 2
fi

case "$1" in
    -h|--help)
        usage
        exit 0
        ;;
    mobile_node|tag)
        role=mobile_node
        feature=device-mobile-node
        default_port=/dev/ttyUSB0
        ;;
    base_station|anchor)
        role=base_station
        feature=device-base-station
        default_port=/dev/ttyUSB1
        ;;
    *)
        echo "error: unknown board role: $1" >&2
        usage >&2
        exit 2
        ;;
esac

port=${2:-$default_port}

repo=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

if [ "${STARLIGHT_IN_CONTAINER:-0}" != 1 ]; then
    if ! command -v docker >/dev/null 2>&1; then
        echo "error: docker not found; cannot start the project container" >&2
        exit 1
    fi

    if [ ! -e "$port" ]; then
        echo "error: serial device not found: $port" >&2
        exit 1
    fi

    port_gid=$(stat -c '%g' "$port")

    if [ -n "${STARLIGHT_IMAGE:-}" ]; then
        image=$STARLIGHT_IMAGE
    else
        image=$(docker image ls --format '{{.Repository}}:{{.Tag}}' hs-starlight |
            head -n 1)
    fi

    if [ -z "$image" ]; then
        echo "error: no starlight image found (expected hs-starlight:<tag>)" >&2
        exit 1
    fi

    if ! docker image inspect "$image" >/dev/null 2>&1; then
        echo "error: image not found: $image" >&2
        exit 1
    fi

    exec docker run --rm \
        --device "$port" \
        --group-add "$port_gid" \
        --volume "$repo:/work" \
        --workdir /work \
        --env STARLIGHT_IN_CONTAINER=1 \
        "$image" \
        /work/scripts/flash.sh "$role" "$port"
fi

if [ ! -e "$port" ]; then
    echo "error: serial device not found in container: $port" >&2
    exit 1
fi

if [ ! -w "$port" ]; then
    echo "error: no write permission for serial device in container: $port" >&2
    exit 1
fi

if [ -f /usr/local/bin/export-esp.sh ]; then
    . /usr/local/bin/export-esp.sh
fi

if ! command -v cargo >/dev/null 2>&1; then
    echo "error: cargo not found in container image" >&2
    exit 1
fi

if ! command -v espflash >/dev/null 2>&1; then
    echo "error: espflash not found in container image" >&2
    exit 1
fi

cd "$repo"

echo "building $role firmware ($feature)"
cargo +esp build -p firmware --release --target xtensa-esp32-none-elf \
    --features "$feature"

image_path=target/xtensa-esp32-none-elf/release/starlight-firmware

if [ ! -f "$image_path" ]; then
    echo "error: firmware image not found: $image_path" >&2
    exit 1
fi

echo "flashing $role to $port"
espflash flash --chip esp32 --port "$port" --ignore-app-descriptor \
    --non-interactive "$image_path"

echo "flashed $role to $port"
