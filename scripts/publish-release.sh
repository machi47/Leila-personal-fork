#!/usr/bin/env bash
set -euo pipefail

: "${GITHUB_SHA:?Missing exact source commit}"
: "${GITHUB_REPOSITORY:?Missing release repository}"
: "${GITHUB_RUN_ID:?Missing workflow run}"
: "${GH_TOKEN:?Missing scoped CI release token}"
: "${LEILA_CANDIDATE_ARTIFACT:?Missing artifact name from the successful build job}"
[[ "$GITHUB_SHA" =~ ^[0-9a-f]{40}$ ]] || { echo 'Invalid full source SHA' >&2; exit 1; }
[[ "$LEILA_CANDIDATE_ARTIFACT" =~ ^Leila-candidate-${GITHUB_SHA}-attempt-[1-9][0-9]*$ ]] || {
    echo 'Artifact name does not identify this source and a build attempt' >&2; exit 1;
}

# This comes from needs.build.outputs, not the current run_attempt. Re-running
# only this failed publish job must reuse the original successful build artifact.
gh run download "$GITHUB_RUN_ID" --name "$LEILA_CANDIDATE_ARTIFACT" --repo "$GITHUB_REPOSITORY" --dir candidate
python3 scripts/prepare-release.py candidate "$GITHUB_SHA" "$GITHUB_REPOSITORY" "$GITHUB_RUN_ID"

tag="performance-${GITHUB_SHA:0:12}"
state=absent
if gh release view "$tag" --repo "$GITHUB_REPOSITORY" --json isDraft,targetCommitish > release-state.json 2>/dev/null; then
    state=$(python3 - <<'PY'
import json, os
with open('release-state.json', encoding='utf-8') as stream:
    release = json.load(stream)
if release['targetCommitish'] != os.environ['GITHUB_SHA']:
    raise SystemExit('Existing release targets different source; refusing to modify it')
if not isinstance(release.get('isDraft'), bool):
    raise SystemExit('Existing release has an invalid draft state')
print('draft' if release['isDraft'] else 'published')
PY
)
fi

# targetCommitish is not proof of an existing tag's target: GitHub ignores the
# requested target when a tag already exists. Resolve the actual Git objects,
# including annotated tags, before changing any existing release or its assets.
python3 - "$tag" "$state" <<'PY'
import json, os, re, subprocess, sys
repository, expected = os.environ['GITHUB_REPOSITORY'], os.environ['GITHUB_SHA']
tag, state = sys.argv[1:]
def api(path):
    result = subprocess.run(['gh', 'api', f'repos/{repository}/{path}'], check=True, text=True, capture_output=True)
    return json.loads(result.stdout)
try:
    refs = api(f'git/matching-refs/tags/{tag}')
    if not isinstance(refs, list):
        raise ValueError('invalid Git tag lookup response')
    matches = [ref for ref in refs if ref.get('ref') == f'refs/tags/{tag}']
    if not matches:
        # A draft may not materialize its tag until publication. Its explicit
        # targetCommitish was already checked, while a published tag must exist.
        if state == 'published':
            raise ValueError('published release has no actual Git tag')
        sys.exit(0)
    if len(matches) != 1:
        raise ValueError('ambiguous Git tag lookup')
    obj, seen = matches[0]['object'], set()
    for _ in range(16):
        sha, kind = obj['sha'], obj['type']
        if not isinstance(sha, str) or not re.fullmatch(r'[0-9a-f]{40}', sha) or sha in seen:
            raise ValueError('invalid or cyclic Git tag target')
        seen.add(sha)
        if kind == 'commit':
            if sha != expected:
                raise ValueError('actual Git tag targets a different commit; refusing release changes')
            break
        if kind != 'tag':
            raise ValueError('Git release tag does not target a commit')
        obj = api(f'git/tags/{sha}')['object']
    else:
        raise ValueError('Git tag nesting exceeds verification limit')
except (ValueError, KeyError, TypeError, subprocess.CalledProcessError) as error:
    raise SystemExit(f'Release tag verification failed: {error}')
PY

if [ "$state" = published ]; then
    gh release view "$tag" --repo "$GITHUB_REPOSITORY" --json url --jq '.url'
    echo 'The release for this exact commit is already published; its assets were preserved.' >> "$GITHUB_STEP_SUMMARY"
    exit 0
fi

# Current GitHub policy can require Workflows:write when the release target
# changes workflows relative to the default branch. GITHUB_TOKEN cannot receive
# that permission. A 403/404 here needs an authorized connected-account/UI
# publisher; this script does not change repository defaults or seek credentials.
# https://docs.github.com/en/rest/releases/releases#create-a-release
if [ "$state" = absent ]; then
    gh release create "$tag" --repo "$GITHUB_REPOSITORY" --target "$GITHUB_SHA" \
        --title "Leila 7900 XT preview ${GITHUB_SHA:0:12}" \
        --notes-file candidate/RELEASE-NOTES.md --draft --prerelease --latest=false
fi

# A failed upload leaves an unpublished draft. Never replace published assets.
extra_evidence=()
if [ -f candidate/r6-native-results.json ]; then
    extra_evidence+=(candidate/r6-native-results.json)
fi
gh release upload "$tag" --repo "$GITHUB_REPOSITORY" --clobber \
    candidate/leila.exe candidate/READ-ME-FIRST.txt candidate/SHA256SUMS.txt \
    candidate/candidate.json candidate/performance-build.json \
    candidate/native-replay.json candidate/native-replay.log candidate/r5-native-results.json \
    candidate/VALIDATION.md candidate/LICENSE.txt "${extra_evidence[@]}"
gh release edit "$tag" --repo "$GITHUB_REPOSITORY" --draft=false --prerelease --latest=false \
    --notes-file candidate/RELEASE-NOTES.md
gh release view "$tag" --repo "$GITHUB_REPOSITORY" --json url --jq '.url' | tee -a "$GITHUB_STEP_SUMMARY"
