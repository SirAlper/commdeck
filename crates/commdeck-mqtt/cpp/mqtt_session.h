// CommDeck facade over Eclipse Paho MQTT C++ (v1.6.0): a synchronous session with plain types that
// ferrobridge 0.3 can bind (ADR-0002). The raw API reaches none of connect, subscribe, publish or
// receive from safe Rust (M0 report): `mqtt::client` cannot be constructed, `connect` and `publish`
// take classes by value, messages are `std::shared_ptr`, timeouts are `std::chrono` templates.
// Measured in M0 as measure/mqtt/mqtt_session.h; this copy adds the connect timeout and marks
// the getters that cannot throw `noexcept`.
#pragma once

#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace mqtt {
class client;
}

namespace commdeck_mqtt {

class Session;

// One received message, copied out of Paho's `const_message_ptr`.
class Received {
public:
  std::string topic() const;
  std::vector<uint8_t> payload() const;
  // `noexcept`: plain reads, so ferrobridge binds them without `Result`.
  int32_t qos() const noexcept;
  bool retained() const noexcept;

private:
  friend class Session;
  Received(std::string topic, std::vector<uint8_t> payload, int32_t qos, bool retained);
  std::string topic_;
  std::vector<uint8_t> payload_;
  int32_t qos_;
  bool retained_;
};

// A connection to one broker. Every call blocks until Paho answers or its timeout expires;
// errors are thrown as `mqtt::exception` (and reach Rust as `Err`).
class Session {
public:
  // `server_uri` is Paho's form, `tcp://host:port`.
  Session(const std::string& server_uri, const std::string& client_id);
  ~Session();
  Session(const Session&) = delete;
  Session& operator=(const Session&) = delete;

  // An empty `user` connects without credentials.
  void connect(const std::string& user, const std::string& password, uint32_t keep_alive_s,
               bool clean_session, uint32_t connect_timeout_s);
  void disconnect();
  bool is_connected() const noexcept;
  void subscribe(const std::string& topic, int32_t qos);
  void unsubscribe(const std::string& topic);
  void publish(const std::string& topic, const uint8_t* data, uint32_t len, int32_t qos,
               bool retain);
  // The next message, or null if none arrives within `timeout_ms`. Throws if the connection is lost.
  std::unique_ptr<Received> try_receive(uint32_t timeout_ms);

private:
  std::unique_ptr<mqtt::client> client_;
};

}  // namespace commdeck_mqtt
