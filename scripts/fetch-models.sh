#!/bin/sh
# Downloads the two models that find and recognise faces in photos. They run on the server
# itself; without them everything else works.
#
#   scripts/fetch-models.sh [DIRECTORY]    default: $MODELS_PATH, or ./models
#
# Both come from the OpenCV Zoo (https://github.com/opencv/opencv_zoo):
#   YuNet, finds faces       MIT License           233 kB
#   SFace, tells them apart  Apache License 2.0     39 MB
set -eu

directory="${1:-${MODELS_PATH:-./models}}"
zoo="https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models"
mkdir -p "$directory"

is_right() { # FILE SHA256
    printf '%s  %s\n' "$2" "$1" | sha256sum -c - >/dev/null 2>&1
}

fetch() { # FOLDER FILE SHA256
    file="$directory/$2"
    if [ -f "$file" ] && is_right "$file" "$3"; then
        echo "$2 is there already"
        return
    fi
    curl -fsSL --retry 3 -o "$file.part" "$zoo/$1/$2"
    if ! is_right "$file.part" "$3"; then
        rm -f "$file.part"
        echo "$2 is not the file that was expected, so it was thrown away" >&2
        exit 1
    fi
    mv "$file.part" "$file"
    echo "$2 downloaded to $directory"
}

fetch face_detection_yunet face_detection_yunet_2023mar.onnx \
    8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4
fetch face_recognition_sface face_recognition_sface_2021dec.onnx \
    0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79
