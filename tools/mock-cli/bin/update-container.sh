#!/bin/bash
# Mock of Apple's update-container.sh: prints what the real one does, slowly,
# so the app's update screens can be tried without touching a real install.
echo "Updating to latest version 1.7.1"
sleep 2; echo "Downloading package from: https://github.com/apple/container/releases/download/1.7.1/container-1.7.1-installer-signed.pkg..."
sleep 3; echo "Installing package to /usr/local..."
sleep 3; echo "Updated successfully"
