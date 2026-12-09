// CommDeck facade over wjwwood/serial: only the gaps that ferrobridge 0.3 cannot bind.
// Fixed-width types instead of `size_t` (FB-001), no overloaded names (FB-008), and the port list as a
// class with accessors instead of public fields (FB-006).
#pragma once

#include <cstdint>
#include <string>
#include <vector>

#include "serial/serial.h"

namespace commdeck_serial {

// Reads up to `len` bytes into `buf`; returns how many were read (fewer on timeout). FB-001, FB-008.
uint32_t read_into(serial::Serial& port, uint8_t* buf, uint32_t len);

// Writes `len` bytes from `data`; returns how many were written (fewer on timeout). FB-001, FB-008.
uint32_t write_bytes(serial::Serial& port, const uint8_t* data, uint32_t len);

// The number of bytes waiting to be read, at most UINT32_MAX. FB-001.
uint32_t bytes_available(serial::Serial& port);

// A snapshot of the serial ports on the system, taken when it is constructed. FB-006.
class PortList {
public:
  PortList();
  uint32_t size() const;
  // Each throws std::out_of_range if `index` is not below size().
  std::string port(uint32_t index) const;
  std::string description(uint32_t index) const;
  std::string hardware_id(uint32_t index) const;

private:
  const serial::PortInfo& at(uint32_t index) const;
  std::vector<serial::PortInfo> ports_;
};

}  // namespace commdeck_serial
