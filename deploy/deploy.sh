#!/bin/bash
set -euo pipefail

readonly directory=/opt/the-hat
readonly repository=ghcr.io/sattukkum/english_hat
readonly state_file="$directory/deployment-state"
readonly image_label=com.tiersall.the-hat.image=production

if ! IFS= read -r sha || [[ ! $sha =~ ^[0-9a-f]{40}$ ]]; then
    echo "Expected a full commit SHA on stdin." >&2
    exit 2
fi
readonly tag="sha-$sha"

exec 9>"$directory/deploy.lock"
flock --exclusive 9

compose() {
    IMAGE_TAG="$1" docker compose --project-name the-hat --project-directory "$directory" \
        --env-file /dev/null --file "$directory/compose.yaml" "${@:2}"
}

check_proxy() {
    local status
    status=$(curl --fail --silent --show-error --noproxy '*' --max-time 10 \
        --resolve hat.tiersall.com:443:127.0.0.1 --output /dev/null --write-out '%{http_code}' \
        https://hat.tiersall.com/healthz) && [[ $status == 204 ]]
}

current=''
previous=''
if [[ -f $state_file ]]; then
    {
        IFS= read -r current
        IFS= read -r previous
    } < "$state_file"
    if [[ ! $current =~ ^sha-[0-9a-f]{40}$ ]] ||
        [[ -n $previous && ! $previous =~ ^sha-[0-9a-f]{40}$ ]]; then
        echo "Invalid deployment state." >&2
        exit 2
    fi
fi

if [[ $tag != "$current" ]]; then
    compose "$tag" pull app
fi
if ! compose "$tag" up --detach --wait --wait-timeout 70 --no-build --pull never app ||
    ! check_proxy; then
    echo "Deployment did not become healthy." >&2
    compose "$tag" ps app || true
    if [[ -n $current && $tag != "$current" ]]; then
        echo "Restoring $current." >&2
        compose "$current" up --detach --wait --wait-timeout 70 --no-build --pull never app
    fi
    exit 1
fi

if [[ $tag != "$current" ]]; then
    previous=$current
    temp=$(mktemp "$directory/deployment-state.XXXXXX")
    trap 'rm -f -- "$temp"' EXIT
    printf '%s\n%s\n' "$tag" "$previous" > "$temp"
    mv -f -- "$temp" "$state_file"
    trap - EXIT
fi

# Remove only SHA tags from this repository. Keep the active and rollback images.
if images=$(docker image ls "$repository" --format '{{.Repository}} {{.Tag}}'); then
    while read -r name old_tag; do
        if [[ $name == "$repository" && $old_tag =~ ^sha-[0-9a-f]{40}$ &&
              $old_tag != "$tag" && $old_tag != "$previous" ]]; then
            docker image rm --no-prune "$repository:$old_tag" ||
                echo "Could not remove $repository:$old_tag." >&2
        fi
    done <<< "$images"
fi

# A rerun may leave an untagged image. The label scopes cleanup to The Hat.
if images=$(docker image ls --no-trunc --filter dangling=true --filter "label=$image_label" --format '{{.ID}}'); then
    while read -r image; do
        if [[ $image =~ ^sha256:[0-9a-f]{64}$ ]]; then
            docker image rm --no-prune "$image" || echo "Could not remove $image." >&2
        fi
    done <<< "$images"
fi
