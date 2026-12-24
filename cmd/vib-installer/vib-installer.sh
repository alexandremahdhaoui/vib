#!/usr/bin/env sh

# Copyright 2026 Alexandre Mahdhaoui
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

set -o nounset
set -o errexit

__VERSION="${1}"

export GOPATH="${GOPATH:-$(go env GOPATH)}"
export GOBIN="${GOBIN:-${GOPATH}/bin}"
export PATH="${GOBIN}:${PATH}"

echo "-- [INFO] installing vib"
go install "github.com/alexandremahdhaoui/vib/cmd/vib@${__VERSION}"

VIB_PROFILE="$(hostname)"
echo "-- [INFO] creating default profile \"${VIB_PROFILE}\""
vib create profile "${VIB_PROFILE}"

echo "-- [INFO] adding vib profile \"${VIB_PROFILE}\" to \".${SHELL}rc\""
cat <<EOF | tee -a "${HOME}/.${SHELL}rc"
. <(vib render profile "${VIB_PROFILE}")
EOF
