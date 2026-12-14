
func encrypt(choice: Int) throws {
	// ...

	let badSalt: Array<UInt8> = [0x2a, 0x3a, 0x80, 0x05]
	let goodSalt = (0..<16).map({ _ in UInt8.random(in: 0...UInt8.max) })
	let randomArray = (0..<10).map({ _ in UInt8.random(in: 0...UInt8.max) })

	switch choice {
	// BAD: Using constant salts for hashing
	case 0:
		_ = try HKDF(password: randomArray, salt: badSalt, info: randomArray, keyLength: 32, variant: Variant.sha2)
	case 1:
		_ = try PKCS5.PBKDF2(password: randomArray, salt: badSalt, iterations: 120120, keyLength: 32)
	case 2:
		_ = try Scrypt(password: randomArray, salt: badSalt, dkLen: 64, N: 16384, r: 8, p: 1)

	// GOOD: Using randomly generated salts for hashing
	case 3:
		_ = try HKDF(password: randomArray, salt: goodSalt, info: randomArray, keyLength: 32, variant: Variant.sha2)
	case 4:
		_ = try PKCS5.PBKDF2(password: randomArray, salt: goodSalt, iterations: 120120, keyLength: 32)
	default:
		_ = try Scrypt(password: randomArray, salt: goodSalt, dkLen: 64, N: 16384, r: 8, p: 1)
	}

	// ...
}
