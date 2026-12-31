#!/usr/bin/env bash
# A plain JVM library. Android supplies org.json at runtime.
set -euo pipefail
cd "$(dirname "$0")"
: "${JSON_JAR:?Set JSON_JAR to an org.json jar}"
out="${1:?Pass an output directory}"
mkdir -p "$out"
jar="$out/words-client-0.3.6.jar"
kotlinc -language-version 2.2 -jvm-target 11 -module-name words_client -cp "$JSON_JAR" WordsClient.kt SelectionPrompt.kt WordChanges.kt -d "$jar"
kotlinc -language-version 2.2 -jvm-target 11 -cp "$jar:$JSON_JAR" WordsClientTest.kt -d "$out/tests.jar"
kotlin -cp "$jar:$JSON_JAR:$out/tests.jar" uk.ccez.words.client.WordsClientTestKt
