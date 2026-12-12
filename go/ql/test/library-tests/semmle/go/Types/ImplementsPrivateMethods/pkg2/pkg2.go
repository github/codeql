package pkg2

import "example.com/implements-private/pkg1"

type SecretIface interface {
	Exported()
	secret()
}

type ImpostorImpl struct{}

func (ImpostorImpl) Exported() {}
func (ImpostorImpl) secret()   {}

type EmbedsConcrete struct {
	pkg1.ValidImpl
}

type EmbedsInterface struct {
	pkg1.SecretIface
}

type SubIface interface {
	pkg1.SecretIface
	Extra()
}

type BothIfaces interface {
	pkg1.SecretIface
	SecretIface
}

func Use() {
	var impostor ImpostorImpl                     // $ implements=pkg1.ExportedOnly implements=pkg2.SecretIface SPURIOUS: implements=pkg1.SecretIface
	var embedsConcrete EmbedsConcrete             // $ implements=pkg1.ExportedOnly implements=pkg1.SecretIface SPURIOUS: implements=pkg2.SecretIface
	var embedsInterface EmbedsInterface           // $ implements=pkg1.ExportedOnly implements=pkg1.SecretIface SPURIOUS: implements=pkg2.SecretIface
	var anonAlias pkg1.AnonSecretAlias            // $ implements=pkg1.ExportedOnly implements=pkg1.SecretIface SPURIOUS: implements=pkg2.SecretIface
	var subIface SubIface                         // $ implements=pkg1.ExportedOnly implements=pkg1.SecretIface SPURIOUS: implements=pkg2.SecretIface
	var bothIfaces BothIfaces                     // $ implements=pkg1.ExportedOnly implements=pkg1.SecretIface implements=pkg2.SecretIface
	var anonStructValid struct{ pkg1.ValidImpl }  // $ implements=pkg1.ExportedOnly implements=pkg1.SecretIface SPURIOUS: implements=pkg2.SecretIface
	var anonStructImpostor struct{ ImpostorImpl } // $ implements=pkg1.ExportedOnly implements=pkg2.SecretIface SPURIOUS: implements=pkg1.SecretIface
	var anonIfacePkg2 interface {                 // $ implements=pkg1.ExportedOnly implements=pkg2.SecretIface SPURIOUS: implements=pkg1.SecretIface
		Exported()
		secret()
	}
	var ptrImpostor *ImpostorImpl         // $ implements=pkg1.ExportedOnly implements=pkg2.SecretIface SPURIOUS: implements=pkg1.SecretIface
	var ptrEmbedsConcrete *EmbedsConcrete // $ implements=pkg1.ExportedOnly implements=pkg1.SecretIface SPURIOUS: implements=pkg2.SecretIface
	_, _, _, _, _, _, _, _, _, _, _ = impostor, embedsConcrete, embedsInterface, anonAlias, subIface, bothIfaces, anonStructValid, anonStructImpostor, anonIfacePkg2, ptrImpostor, ptrEmbedsConcrete
}
