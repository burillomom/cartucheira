#!/usr/bin/env bash
set -euo pipefail

# Cartucheira - Helper to pin an external SSD to a stable /mnt/ssds/<slug> path
# using /etc/fstab (nofail,noauto) + udev auto-mount on hotplug.
#
# Usage:
#   sudo bash packaging/setup-stable-mounts.sh \
#     --uuid <PARTITION_UUID> \
#     --name <slug> \
#     --label "<Display Name>" \
#     [--fs ext4|ntfs3|btrfs] \
#     [--user <linux-username>]

UUID=""
SLUG=""
LABEL=""
FSTYPE="ext4"
TARGET_USER="${SUDO_USER:-$USER}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --uuid) UUID="$2"; shift 2 ;;
    --name) SLUG="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    --fs) FSTYPE="$2"; shift 2 ;;
    --user) TARGET_USER="$2"; shift 2 ;;
    -h|--help)
      sed -n '3,13p' "$0"
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

if [[ $EUID -ne 0 ]]; then
  echo "Run with sudo." >&2
  exit 1
fi

if [[ -z "$UUID" || -z "$SLUG" || -z "$LABEL" ]]; then
  echo "Missing required flags: --uuid, --name, --label" >&2
  echo "Tip: run 'lsblk -f' to inspect your partition UUID and filesystem." >&2
  exit 1
fi

if [[ ! "$SLUG" =~ ^[a-z0-9_-]+$ ]]; then
  echo "Invalid --name '$SLUG' (use lowercase letters, numbers, '-' or '_')." >&2
  exit 1
fi

TARGET_UID="$(id -u "$TARGET_USER")"
TARGET_GID="$(id -g "$TARGET_USER")"
MOUNT_DIR="/mnt/ssds/${SLUG}"
UNIT_NAME="mnt-ssds-${SLUG}.mount"
GVFS_LABEL="${LABEL// /%20}"
RULES_FILE="/etc/udev/rules.d/99-cartucheira-ssds.rules"

mkdir -p "$MOUNT_DIR"
chown "${TARGET_USER}:${TARGET_USER}" /mnt/ssds "$MOUNT_DIR"

case "$FSTYPE" in
  ntfs|ntfs3)
    FSTAB_LINE="UUID=${UUID} ${MOUNT_DIR} ntfs3 rw,uid=${TARGET_UID},gid=${TARGET_GID},nofail,noauto,x-gvfs-show,x-gvfs-name=${GVFS_LABEL} 0 0"
    ;;
  ext4|btrfs)
    FSTAB_LINE="UUID=${UUID} ${MOUNT_DIR} ${FSTYPE} defaults,noatime,nofail,noauto,x-gvfs-show,x-gvfs-name=${GVFS_LABEL} 0 0"
    ;;
  *)
    echo "Unsupported filesystem '$FSTYPE' (use ext4, btrfs, or ntfs3)." >&2
    exit 1
    ;;
esac

if ! grep -qi "UUID=${UUID}" /etc/fstab; then
  cp /etc/fstab "/etc/fstab.cartucheira.$(date +%Y%m%d_%H%M%S).bak"
  echo "$FSTAB_LINE" >> /etc/fstab
  echo "Added fstab entry: ${UUID} -> ${MOUNT_DIR}"
else
  echo "UUID ${UUID} is already present in /etc/fstab."
fi

touch "$RULES_FILE"
RULE_LINE="ACTION==\"add\", SUBSYSTEM==\"block\", ENV{ID_FS_UUID}==\"${UUID}\", TAG+=\"systemd\", ENV{SYSTEMD_WANTS}=\"${UNIT_NAME}\""
if ! grep -qi "${UUID}" "$RULES_FILE"; then
  echo "$RULE_LINE" >> "$RULES_FILE"
  echo "Added udev rule in ${RULES_FILE}"
else
  echo "udev rule for ${UUID} already exists."
fi

systemctl daemon-reload
udevadm control --reload-rules

if blkid -U "$UUID" >/dev/null 2>&1; then
  systemctl start "$UNIT_NAME" || true
  if [[ "$FSTYPE" == "ext4" || "$FSTYPE" == "btrfs" ]]; then
    chown "${TARGET_USER}:${TARGET_USER}" "$MOUNT_DIR" || true
  fi
  echo "Mounted ${LABEL} at ${MOUNT_DIR}"
else
  echo "Drive is currently unplugged; it will auto-mount at ${MOUNT_DIR} next time you plug it in."
fi
