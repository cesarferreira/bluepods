use anyhow::{anyhow, bail, ensure, Context, Result};
use objc2_core_audio::*;
use objc2_core_foundation::{CFRetained, CFString};
use std::mem::size_of;
use std::ptr::{self, NonNull};
use std::thread;
use std::time::{Duration, Instant};

const OUTPUT_TIMEOUT: Duration = Duration::from_secs(5);
const SWITCH_TIMEOUT: Duration = Duration::from_secs(2);
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const SYSTEM_AUDIO_OBJECT: AudioObjectID = kAudioObjectSystemObject as AudioObjectID;

pub fn default_output_name() -> Result<String> {
    device_string(default_output_id()?, kAudioObjectPropertyName)
}

pub fn switch_output(address: &str, name: &str, unique_name: bool) -> Result<()> {
    let bluetooth_address = normalize_address(address).context("Invalid Bluetooth address")?;
    let mut output = wait_for(OUTPUT_TIMEOUT, || {
        let outputs = device_ids()?.into_iter().filter_map(bluetooth_output);
        select_output(outputs, &bluetooth_address, name, unique_name)
    })?
    .context("The Bluetooth device did not appear as an audio output within 5 seconds")?;

    let mut property = global_property(kAudioHardwarePropertyDefaultOutputDevice);
    // Core Audio reads one device ID from the supplied buffer.
    let status = unsafe {
        AudioObjectSetPropertyData(
            SYSTEM_AUDIO_OBJECT,
            NonNull::from(&mut property),
            0,
            ptr::null(),
            size_of::<AudioObjectID>() as u32,
            NonNull::from(&mut output).cast(),
        )
    };
    check_status(status).context("macOS rejected the audio output change")?;

    wait_for(SWITCH_TIMEOUT, || {
        Ok((default_output_id()? == output).then_some(()))
    })?
    .context("macOS did not confirm the new default audio output")
}

fn wait_for<T>(
    timeout: Duration,
    mut probe: impl FnMut() -> Result<Option<T>>,
) -> Result<Option<T>> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(value) = probe()? {
            return Ok(Some(value));
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(None);
        }
        thread::sleep(POLL_INTERVAL.min(remaining));
    }
}

struct OutputDevice {
    id: AudioObjectID,
    address: Option<String>,
    name: Option<String>,
}

fn bluetooth_output(id: AudioObjectID) -> Option<OutputDevice> {
    let transport = device_number(id, global_property(kAudioDevicePropertyTransportType)).ok()?;
    if transport != kAudioDeviceTransportTypeBluetooth
        && transport != kAudioDeviceTransportTypeBluetoothLE
    {
        return None;
    }
    let mut property = global_property(kAudioDevicePropertyDeviceCanBeDefaultDevice);
    property.mScope = kAudioObjectPropertyScopeOutput;
    if device_number(id, property).ok()? == 0 {
        return None;
    }

    let uid = device_string(id, kAudioDevicePropertyDeviceUID).ok()?;
    // Bluetooth UIDs can use separate suffixes for the playback and microphone endpoints.
    let address = normalize_address(uid.strip_suffix(":output").unwrap_or(&uid));
    let name = match &address {
        None => device_string(id, kAudioObjectPropertyName).ok(),
        Some(_) => None,
    };
    Some(OutputDevice { id, address, name })
}

fn normalize_address(address: &str) -> Option<String> {
    let hex = address.replace(['-', ':'], "");
    (hex.len() == 12 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

fn select_output(
    outputs: impl Iterator<Item = OutputDevice>,
    address: &str,
    name: &str,
    unique_name: bool,
) -> Result<Option<AudioObjectID>> {
    let mut address_matches = Vec::new();
    let mut name_matches = Vec::new();
    for output in outputs {
        match output.address.as_deref() {
            Some(candidate) if candidate == address => address_matches.push(output.id),
            None if unique_name && output.name.as_deref() == Some(name) => {
                name_matches.push(output.id);
            }
            _ => {}
        }
    }

    let matches = if address_matches.is_empty() {
        &name_matches
    } else {
        &address_matches
    };
    match matches.as_slice() {
        [] => Ok(None),
        [id] => Ok(Some(*id)),
        _ => bail!("Multiple audio outputs match this Bluetooth device"),
    }
}

fn global_property(selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

fn check_status(status: i32) -> Result<()> {
    ensure!(status == 0, "Core Audio returned OSStatus {status}");
    Ok(())
}

fn default_output_id() -> Result<AudioObjectID> {
    device_number(
        SYSTEM_AUDIO_OBJECT,
        global_property(kAudioHardwarePropertyDefaultOutputDevice),
    )
    .context("Could not read the default audio output")
}

fn device_number(id: AudioObjectID, property: AudioObjectPropertyAddress) -> Result<u32> {
    let mut value = 0u32;
    read_property(id, property, &mut value)?;
    Ok(value)
}

fn device_string(id: AudioObjectID, selector: AudioObjectPropertySelector) -> Result<String> {
    let mut value = ptr::null_mut::<CFString>();
    read_property(id, global_property(selector), &mut value)?;
    let value = NonNull::new(value).ok_or_else(|| anyhow!("Core Audio returned no string"))?;
    // Core Audio transfers ownership of the returned CFString to the caller.
    Ok(unsafe { CFRetained::from_raw(value) }.to_string())
}

fn read_property<T>(
    id: AudioObjectID,
    mut property: AudioObjectPropertyAddress,
    value: &mut T,
) -> Result<()> {
    let expected = size_of::<T>() as u32;
    let mut size = expected;
    // Every caller supplies storage of the type documented for its property.
    let status = unsafe {
        AudioObjectGetPropertyData(
            id,
            NonNull::from(&mut property),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(value).cast(),
        )
    };
    check_status(status)?;
    ensure!(
        size == expected,
        "Core Audio returned an unexpected property size"
    );
    Ok(())
}

fn device_ids() -> Result<Vec<AudioObjectID>> {
    let mut property = global_property(kAudioHardwarePropertyDevices);
    let mut size = 0;
    // Core Audio writes the byte length of the device ID array into size.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            SYSTEM_AUDIO_OBJECT,
            NonNull::from(&mut property),
            0,
            ptr::null(),
            NonNull::from(&mut size),
        )
    };
    check_status(status).context("Could not read the size of the audio device list")?;

    let id_size = size_of::<AudioObjectID>();
    let mut devices = vec![0; size as usize / id_size];
    if devices.is_empty() {
        return Ok(devices);
    }
    size = (devices.len() * id_size) as u32;
    // The vector contains enough initialized storage for the supplied byte count.
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM_AUDIO_OBJECT,
            NonNull::from(&mut property),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::new(devices.as_mut_ptr()).unwrap().cast(),
        )
    };
    if status == kAudioHardwareBadPropertySizeError {
        // A device appeared between the size query and the read. Poll again.
        return Ok(Vec::new());
    }
    check_status(status).context("Could not read the audio device list")?;
    devices.truncate(size as usize / id_size);
    Ok(devices)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: &str = "aabbccddeeff";

    #[test]
    fn address_match_takes_precedence_over_name() {
        let matched_address = OutputDevice {
            id: 1,
            address: normalize_address("AA-BB-CC-DD-EE-FF"),
            name: None,
        };
        let matched_name = OutputDevice {
            id: 2,
            address: None,
            name: Some("Headphones".into()),
        };
        let outputs = [matched_name, matched_address].into_iter();
        assert_eq!(
            select_output(outputs, ADDRESS, "Headphones", true).unwrap(),
            Some(1)
        );
    }

    #[test]
    fn unknown_uid_requires_a_unique_name() {
        let outputs = || {
            [OutputDevice {
                id: 1,
                address: None,
                name: Some("Headphones".into()),
            }]
            .into_iter()
        };
        assert_eq!(
            select_output(outputs(), ADDRESS, "Headphones", true).unwrap(),
            Some(1)
        );
        assert_eq!(
            select_output(outputs(), ADDRESS, "Headphones", false).unwrap(),
            None
        );
        assert!(select_output(outputs().chain(outputs()), ADDRESS, "Headphones", true).is_err());
    }

    #[test]
    fn polling_waits_for_an_output_and_can_time_out() {
        let mut attempts = 0;
        let result = wait_for(Duration::from_secs(1), || {
            attempts += 1;
            Ok((attempts == 2).then_some(42))
        });
        assert_eq!(result.unwrap(), Some(42));
        assert_eq!(wait_for::<u32>(Duration::ZERO, || Ok(None)).unwrap(), None);
    }
}
