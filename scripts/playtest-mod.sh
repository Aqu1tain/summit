#!/bin/sh
# Builds assets/playtest/SummitPlaytest.dll, the button that leaves a test for Summit.
# usage: playtest-mod.sh <folder of Celeste.dll, with Everest installed>
set -e
celeste=$(cd "$1" && pwd)
cd "$(dirname "$0")/../assets/playtest"
build=$(mktemp -d)
cp SummitPlaytest.cs SummitPlaytest.csproj "$build"
"${DOTNET:-dotnet}" build "$build" -c Release -o "$build/out" -p:Celeste="$celeste" --nologo -v quiet
cp "$build/out/SummitPlaytest.dll" .
rm -r "$build"
echo "assets/playtest/SummitPlaytest.dll"
