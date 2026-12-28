#!/usr/bin/env bash
# GitHub Actions only: load the Developer ID certificate into a throwaway
# keychain and export what signing and notarization need to later steps.
set -euo pipefail

[[ ${GITHUB_ACTIONS:-} == true ]] || { echo 'Run this only on GitHub Actions.' >&2; exit 1; }
for name in MACOS_CERTIFICATE_P12 MACOS_CERTIFICATE_PASSWORD APPLE_API_KEY_P8 APPLE_API_KEY_ID APPLE_API_ISSUER_ID; do
    if [[ -z ${!name:-} ]]; then
        echo "::error title=Mac signing is not set up::Missing repository secret $name (see docs/macos-distribution.md)"
        exit 1
    fi
done

umask 077
keychain="$RUNNER_TEMP/signing.keychain-db"
password=$(openssl rand -hex 24)
echo "::add-mask::$password"
trap 'rm -f "$RUNNER_TEMP/certificate.p12"' EXIT
base64 --decode <<<"$MACOS_CERTIFICATE_P12" > "$RUNNER_TEMP/certificate.p12"
printf '%s\n' "$APPLE_API_KEY_P8" > "$RUNNER_TEMP/notary-key.p8"

security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$RUNNER_TEMP/certificate.p12" -k "$keychain" -f pkcs12 \
    -P "$MACOS_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null
security list-keychains -d user -s "$keychain" login.keychain-db

identity=$(security find-identity -v -p codesigning "$keychain" | awk '/Developer ID Application/ {print $2; exit}')
[[ -n $identity ]] || { echo '::error::The certificate is not a valid Developer ID Application identity'; exit 1; }
{
    echo "ASSETVAULT_SIGN_IDENTITY=$identity"
    echo "NOTARY_KEY=$RUNNER_TEMP/notary-key.p8"
    echo "NOTARY_KEY_ID=$APPLE_API_KEY_ID"
    echo "NOTARY_ISSUER=$APPLE_API_ISSUER_ID"
} >> "$GITHUB_ENV"
