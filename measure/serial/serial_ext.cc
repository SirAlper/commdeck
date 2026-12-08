#include "serial_ext.h"

#include <limits>
#include <stdexcept>

namespace commdeck_serial {

uint32_t read_into(serial::Serial& port, uint8_t* buf, uint32_t len) {
  if (len == 0) return 0;
  // Serial::read returns at most `len`, so the result fits.
  return static_cast<uint32_t>(port.read(buf, len));
}

uint32_t write_bytes(serial::Serial& port, const uint8_t* data, uint32_t len) {
  if (len == 0) return 0;  // never reach `&data[0]` of an empty vector (serial.cc:266)
  return static_cast<uint32_t>(port.write(data, len));
}

uint32_t bytes_available(serial::Serial& port) {
  size_t n = port.available();
  size_t max = std::numeric_limits<uint32_t>::max();
  return static_cast<uint32_t>(n < max ? n : max);
}

PortList::PortList() : ports_(serial::list_ports()) {}

uint32_t PortList::size() const { return static_cast<uint32_t>(ports_.size()); }

const serial::PortInfo& PortList::at(uint32_t index) const {
  if (index >= ports_.size()) {
    throw std::out_of_range("port index " + std::to_string(index) + " is out of range (" +
                            std::to_string(ports_.size()) + " ports)");
  }
  return ports_[index];
}

std::string PortList::port(uint32_t index) const { return at(index).port; }

std::string PortList::description(uint32_t index) const { return at(index).description; }

std::string PortList::hardware_id(uint32_t index) const { return at(index).hardware_id; }

}  // namespace commdeck_serial
