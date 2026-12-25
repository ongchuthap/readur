#!/bin/sh
# Downloads the models that find and recognise faces in photos and those that read Vietnamese.
# They run on the server itself. Without the first two photos are shown without people; without
# the others Tesseract reads Vietnamese, with more mistakes. Everything else works.
#
#   scripts/fetch-models.sh [DIRECTORY]    default: $MODELS_PATH, or ./models
#
# From the OpenCV Zoo (https://github.com/opencv/opencv_zoo):
#   YuNet, finds faces                 MIT License           233 kB
#   SFace, tells them apart            Apache License 2.0     39 MB
# From Hugging Face (https://huggingface.co):
#   PP-OCRv6 tiny, finds lines         Apache License 2.0    1.8 MB
#     PaddlePaddle/PP-OCRv6_tiny_det_onnx
#   PP-OCRv5 mobile, reads Vietnamese  Apache License 2.0    8.1 MB
#     dekthedev/PP-OCRv5-mobile-rec-vi-synth-RK3588
set -eu

directory="${1:-${MODELS_PATH:-./models}}"
zoo="https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models"
hub="https://huggingface.co"
lines="$hub/PaddlePaddle/PP-OCRv6_tiny_det_onnx/resolve/2ba1506c0380b8f0b03dd142459aac66d4421f6c"
letters="$hub/dekthedev/PP-OCRv5-mobile-rec-vi-synth-RK3588/resolve/6bf8e49a3e20eefc3b1f719b49038d22cba57706"
mkdir -p "$directory"

# Some versions of macOS have shasum only.
if command -v sha256sum >/dev/null 2>&1; then
    sum="sha256sum"
elif command -v shasum >/dev/null 2>&1; then
    sum="shasum -a 256"
else
    echo "sha256sum or shasum is needed to check the models" >&2
    exit 1
fi

is_right() { # FILE SHA256
    printf '%s  %s\n' "$2" "$1" | $sum -c - >/dev/null 2>&1
}

fetch() { # URL FILE SHA256
    file="$directory/$2"
    if [ -f "$file" ] && is_right "$file" "$3"; then
        echo "$2 is there already"
        return
    fi
    curl -fsSL --retry 3 -o "$file.part" "$1"
    if ! is_right "$file.part" "$3"; then
        rm -f "$file.part"
        echo "$2 is not the file that was expected, so it was thrown away" >&2
        exit 1
    fi
    mv "$file.part" "$file"
    echo "$2 downloaded to $directory"
}

fetch "$zoo/face_detection_yunet/face_detection_yunet_2023mar.onnx" \
    face_detection_yunet_2023mar.onnx \
    8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4
fetch "$zoo/face_recognition_sface/face_recognition_sface_2021dec.onnx" \
    face_recognition_sface_2021dec.onnx \
    0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79
fetch "$lines/inference.onnx" PP-OCRv6_tiny_det.onnx \
    193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8
fetch "$letters/ppocrv5_vi_rec.onnx" PP-OCRv5_mobile_rec_vi.onnx \
    7b024adc9b764447ed81704bf845c84ceb493bdf69b2f0053af2d29c184b84a3
fetch "$letters/vi_dict.txt" PP-OCRv5_mobile_rec_vi.txt \
    0081e7f08724242c40ca7be750260c158c2431a120db5f7e1bdff8a5afaba76d
