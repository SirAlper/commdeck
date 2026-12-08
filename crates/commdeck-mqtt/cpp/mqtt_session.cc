#include "mqtt_session.h"

#include <chrono>
#include <stdexcept>
#include <utility>

#include "mqtt/client.h"

namespace commdeck_mqtt {

Received::Received(std::string topic, std::vector<uint8_t> payload, int32_t qos, bool retained)
    : topic_(std::move(topic)), payload_(std::move(payload)), qos_(qos), retained_(retained) {}

std::string Received::topic() const { return topic_; }
std::vector<uint8_t> Received::payload() const { return payload_; }
int32_t Received::qos() const noexcept { return qos_; }
bool Received::retained() const noexcept { return retained_; }

// Paho copies both strings into its `create_options` (include/mqtt/create_options.h:82,85,134).
Session::Session(const std::string& server_uri, const std::string& client_id)
    : client_(new mqtt::client(server_uri, client_id)) {}

Session::~Session() {
  try {
    if (client_->is_connected()) client_->disconnect();
  } catch (...) {
    // A destructor must not throw; the connection is torn down with the client.
  }
}

void Session::connect(const std::string& user, const std::string& password, uint32_t keep_alive_s,
                      bool clean_session, uint32_t connect_timeout_s) {
  mqtt::connect_options opts;
  opts.set_keep_alive_interval(static_cast<int>(keep_alive_s));
  opts.set_connect_timeout(static_cast<int>(connect_timeout_s));
  opts.set_clean_session(clean_session);
  if (!user.empty()) {
    opts.set_user_name(user);
    opts.set_password(password);
  }
  client_->connect(opts);  // also starts consuming (client.cpp:85-87)
}

void Session::disconnect() { client_->disconnect(); }

// MQTTAsync_isConnected only reads a flag under a mutex (externals/paho.mqtt.c/src/MQTTAsync.c:1426).
bool Session::is_connected() const noexcept { return client_->is_connected(); }

// The C library copies topic filters (MQTTAsync.c:1122, :1256).
void Session::subscribe(const std::string& topic, int32_t qos) { client_->subscribe(topic, qos); }

void Session::unsubscribe(const std::string& topic) { client_->unsubscribe(topic); }

void Session::publish(const std::string& topic, const uint8_t* data, uint32_t len, int32_t qos,
                      bool retain) {
  // `mqtt::message` copies the topic and the payload before the call returns.
  client_->publish(mqtt::message(topic, data, len, qos, retain));
}

std::unique_ptr<Received> Session::try_receive(uint32_t timeout_ms) {
  mqtt::const_message_ptr msg;
  if (!client_->try_consume_message_for(&msg, std::chrono::milliseconds(timeout_ms))) {
    return nullptr;
  }
  if (!msg) throw std::runtime_error("the connection to the broker was lost");
  const std::string& payload = msg->get_payload();
  return std::unique_ptr<Received>(new Received(
      msg->get_topic(), std::vector<uint8_t>(payload.begin(), payload.end()), msg->get_qos(),
      msg->is_retained()));
}

}  // namespace commdeck_mqtt
