package main

import (
	"bytes"
	"encoding/json"
	"encoding/pem"
)

func encryptValue(v interface{}) ([]byte, error) {
	jsonData, err := json.Marshal(v) // $ Source
	if err != nil {
		return nil, err
	}
	size := len(jsonData) + (len(jsonData) % 16) // $ Alert
	buffer := make([]byte, size)
	copy(buffer, jsonData)
	return encryptBuffer(buffer)
}

func encodePemDeferred(b *pem.Block) *bytes.Buffer {
	buf := &bytes.Buffer{}
	defer pem.Encode(buf, b) // $ Source
	return buf
}

func encryptDeferredPem(b *pem.Block) ([]byte, error) {
	pemData := encodePemDeferred(b).Bytes()
	size := len(pemData) + (len(pemData) % 16) // $ Alert
	buffer := make([]byte, size)
	copy(buffer, pemData)
	return encryptBuffer(buffer)
}
