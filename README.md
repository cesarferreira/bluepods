# BluePods

> A user-friendly CLI tool to manage Bluetooth devices on macOS.

![BluePods](media/ss2.png)


## Features

- 🔍 Fuzzy search for device names
- 📱 Easy connection/disconnection to devices by name
- 🎧 Optional switch to the connected headphones as the Mac's default audio output
- 🎨 Colored output for better visibility
- ✨ Case-insensitive matching
- 📊 Comprehensive system status view 

## Usage

### List all paired devices
```bash
bluepods list
```

This will show all paired Bluetooth devices with their connection status.

### Connect to a device
```bash
bluepods connect "AirPods Pro"
```

To connect and switch the Mac's default audio output to the headphones:

```bash
bluepods connect "AirPods Pro" --switch-output
```

If macOS cannot switch output, BluePods reports the error and leaves the Bluetooth connection active.

### Disconnect from a device
```bash
bluepods disconnect "AirPods Pro"
```

You can use partial names for both connect and disconnect commands, and the search is case-insensitive:
```bash
bluepods connect airpods
bluepods disconnect airpods
```

If multiple devices match your search, BluePods lists them and uses the best match.


### Show Bluetooth Status
```bash
bluepods status
```

![Status](media/status.png)


This will display a comprehensive overview of your Bluetooth system:
- Bluetooth power state
- Default audio output device
- List of paired devices with connection status
- System discoverable state


## Prerequisites

- macOS
- [blueutil](https://github.com/toy/blueutil) installed (`brew install blueutil`)
- Rust and Cargo installed

## Installation

1. Install the `bluepods` binary using Cargo:
```bash
cargo install bluepods
```

This will install the `bluepods` binary in your system, making it available globally.

### Manual install
1. Clone this repository
2. Build and install the binary:
```bash
cargo install --path .
```

This will install the `bluepods` binary in your system, making it available globally.
