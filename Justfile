# Nova Workstation — Justfile
#
# Prerequisiti per il build locale (ricette build-iso / build-all):
#   - Fedora 45 (il build gira solo su Fedora: livemedia-creator
#     installa pacchetti Fedora e crea immagini Fedora)
#   - root (livemedia-creator richiede privilegi: loop device, mount)
#   - lorax + git installati (dnf install -y lorax git)
#   - Rust stabile + dipendenze GTK/libadwaita per il job cargo
#     (oppure binari già pronti nei percorsi attesi da
#     scripts/make-overlay-tarball.sh)
#   - rete (download pacchetti + overlay HTTP locale sulla porta 8000)
#   - spazio: ~20 GB liberi per build ISO (pacchetti + squashfs)
#
# La CI (.github/workflows/build.yml) fa lo stesso flusso in un
# container fedora:45 privilegiato; in locale il flusso è identico.

fedora_major_version := "45"
export vm_ram := env("VM_RAM", "8192")
export vm_cpus := env("VM_CPUS", "4")

# Elenca le ricette.
default:
    @just --list

# Crea output/overlay.tar.gz + output/SHA256SUMS dai binari Rust e da

# system_files/. Fallisce se manca un input (niente placeholder).
make-overlay:
    bash scripts/make-overlay-tarball.sh

# Costruisce la live ISO di un desktop (gnome|cosmic|hyprland|mangowc|niri).
# Avvia il server HTTP dell'overlay sulla porta 8000, lancia
# livemedia-creator in --no-virt (il %post deve raggiungere
# localhost:8000: con la VM di default localhost sarebbe la VM) e

# scrive ISO + SHA256SUMS in output/<de>/.
build-iso de: make-overlay
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ "$(id -u)" -ne 0 ]]; then
        echo "ERROR: build-iso requires root — run: sudo just build-iso {{ de }}" >&2
        exit 1
    fi
    if [[ ! -f /etc/fedora-release ]]; then
        echo "ERROR: build-iso requires Fedora (found no /etc/fedora-release)" >&2
        exit 1
    fi
    if ! command -v livemedia-creator >/dev/null 2>&1; then
        echo "ERROR: livemedia-creator not found — install it: dnf install -y lorax" >&2
        exit 1
    fi
    iso_date="$(date +%Y%m%d)"
    iso_name="novaworkstation-{{ de }}-45-${iso_date}.iso"
    mkdir -p "output/{{ de }}"
    python3 -m http.server 8000 --directory output >/tmp/nw-http-server.log 2>&1 &
    server_pid=$!
    trap 'kill "${server_pid}" 2>/dev/null || true' EXIT
    sleep 2
    curl -fsSI "http://localhost:8000/overlay.tar.gz" >/dev/null
    livemedia-creator --no-virt --make-iso --iso-only \
        --ks "kickstart/novaworkstation-{{ de }}.ks" \
        --iso-name "${iso_name}" \
        --project "Nova Workstation" \
        --volid "Nova-Workstation-45-{{ de }}" \
        --releasever "{{ fedora_major_version }}" \
        --resultdir "output/{{ de }}"
    ( cd "output/{{ de }}" && sha256sum *.iso > SHA256SUMS )
    ls -lh "output/{{ de }}/"

# Costruisce le ISO di tutti e cinque i desktop, in sequenza.
build-all:
    #!/usr/bin/env bash
    set -euo pipefail
    for de in gnome cosmic hyprland mangowc niri; do
        echo "=== Building ${de} ==="
        just build-iso "${de}"
    done

# Percorso della ISO di un desktop (primo match in output/<de>/).
[private]
iso-path de:
    #!/usr/bin/env bash
    set -euo pipefail
    iso=$(ls output/{{ de }}/novaworkstation-{{ de }}-45-*.iso 2>/dev/null | head -n 1)
    if [[ -z "${iso}" ]]; then
        echo "ERROR: no ISO found for {{ de }} — run: just build-iso {{ de }}" >&2
        exit 1
    fi
    echo "${iso}"

# Avvia la ISO di un desktop in VM (QEMU/KVM, OVMF). Crea un disco

# scratch qcow2 da 64G in output/iso/ per l'installazione di prova.
run-vm-iso de: && (_run-vm-iso de)

[private]
_run-vm-iso de:
    #!/usr/bin/env bash
    set -euo pipefail
    artifact=$(just iso-path "{{ de }}")
    if ! command -v qemu-system-x86_64 >/dev/null 2>&1; then
        echo "ERROR: qemu-system-x86_64 not found — install qemu-system-x86" >&2
        exit 1
    fi
    ovmf_code=""
    for f in \
        /usr/share/edk2/ovmf/OVMF_CODE.fd \
        /usr/share/OVMF/OVMF_CODE.fd \
        /usr/share/OVMF/OVMF_CODE_4M.fd \
        /usr/share/edk2/x64/OVMF_CODE.4m.fd \
        /usr/share/qemu/OVMF_CODE.fd; do
        [[ -f "${f}" ]] && { ovmf_code="${f}"; break; }
    done
    if [[ -z "${ovmf_code}" ]]; then
        echo "ERROR: OVMF firmware not found — install edk2-ovmf (Fedora) or ovmf (Debian/Ubuntu)" >&2
        exit 1
    fi
    ovmf_vars_src=""
    for f in \
        /usr/share/edk2/ovmf/OVMF_VARS.fd \
        /usr/share/OVMF/OVMF_VARS.fd \
        /usr/share/OVMF/OVMF_VARS_4M.fd \
        /usr/share/edk2/x64/OVMF_VARS.4m.fd \
        /usr/share/qemu/OVMF_VARS.fd; do
        [[ -f "${f}" ]] && { ovmf_vars_src="${f}"; break; }
    done
    ovmf_vars=$(mktemp /tmp/OVMF_VARS.XXXXXX.fd)
    [[ -n "${ovmf_vars_src}" ]] && cp "${ovmf_vars_src}" "${ovmf_vars}"
    trap 'rm -f "${ovmf_vars}"' EXIT
    ssh_port=2222
    while ss -tunalp 2>/dev/null | grep -q ":${ssh_port} "; do
        ssh_port=$(( ssh_port + 1 ))
    done
    target="output/iso/target-{{ de }}.qcow2"
    if [[ ! -f "${target}" ]]; then
        echo "==> Creating the ISO's scratch target disk: ${target} (64G sparse)"
        mkdir -p output/iso
        qemu-img create -f qcow2 "${target}" 64G >/dev/null
    fi
    args=(
        -machine q35
        -accel kvm
        -cpu host
        -smp "${vm_cpus}"
        -m "${vm_ram}"
        -device virtio-vga
        -device virtio-keyboard
        -device virtio-mouse
        -device virtio-net-pci,netdev=net0
        -netdev "user,id=net0,hostfwd=tcp:127.0.0.1:${ssh_port}-:22"
        -drive "if=pflash,format=raw,readonly=on,file=${ovmf_code}"
        -drive "if=pflash,format=raw,file=${ovmf_vars}"
        -drive "file=${artifact},media=cdrom,readonly=on,format=raw"
        -drive "file=$(realpath "${target}"),if=virtio,format=qcow2"
        -boot order=d
    )
    if [[ -n "${DISPLAY:-}" || -n "${WAYLAND_DISPLAY:-}" ]]; then
        args+=(-display gtk)
    else
        echo "==> No display detected: serial console on stdio (Ctrl-A X to quit)"
        args+=(-display none -serial mon:stdio)
    fi
    echo "==> Booting ${artifact}"
    echo "    RAM: ${vm_ram}M, CPUs: ${vm_cpus}, ssh: ssh -p ${ssh_port} <user>@127.0.0.1"
    qemu-system-x86_64 "${args[@]}"

# Controlli statici: sintassi bash degli script (+ shellcheck se c'è),
# formattazione del Justfile, YAML del workflow, sintassi kickstart

# (ksvalidator se c'è pykickstart, altrimenti controllo strutturale).
lint:
    #!/usr/bin/env bash
    set -euo pipefail
    for f in scripts/*.sh; do bash -n "${f}"; done
    echo "bash -n: OK on scripts/*.sh"
    if command -v shellcheck >/dev/null 2>&1; then
        shellcheck scripts/*.sh
        echo "shellcheck: OK"
    else
        echo "shellcheck not installed — skipped"
    fi

check: lint
    #!/usr/bin/env bash
    set -euo pipefail
    just --fmt --check --unstable
    python3 -c "import yaml, sys; yaml.safe_load(open('.github/workflows/build.yml')); print('workflow YAML: OK')"
    if command -v ksvalidator >/dev/null 2>&1; then
        for f in kickstart/*.ks; do ksvalidator --version F45 "${f}"; done
        echo "ksvalidator: OK on kickstart/*.ks"
    else
        echo "ksvalidator not installed — structural check only:"
        for f in kickstart/*.ks; do
            grep -q '^%packages' "${f}" && grep -q '^%end' "${f}" || { echo "FAIL: ${f} missing %packages/%end" >&2; exit 1; }
            echo "  ${f}: %packages/%end present"
        done
    fi

# Rimuove gli artefatti di build (ISO, overlay, dischi VM).
clean:
    rm -rf output overlay.tar.gz SHA256SUMS
