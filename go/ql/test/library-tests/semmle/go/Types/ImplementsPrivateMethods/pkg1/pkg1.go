package pkg1

type ExportedOnly interface {
	Exported()
}

type SecretIface interface {
	Exported()
	secret()
}

type AnonSecretAlias = interface {
	Exported()
	secret()
}

type ValidImpl struct{}

func (ValidImpl) Exported() {}
func (ValidImpl) secret()   {}

type PtrValidImpl struct{}

func (*PtrValidImpl) Exported() {}
func (*PtrValidImpl) secret()   {}

func Use() {
	var valid ValidImpl           // $ implements=pkg1.ExportedOnly implements=pkg1.SecretIface SPURIOUS: implements=pkg2.SecretIface
	var ptrValid *PtrValidImpl    // $ implements=pkg1.ExportedOnly implements=pkg1.SecretIface SPURIOUS: implements=pkg2.SecretIface
	var valPtrValid PtrValidImpl  // $
	var anonIfacePkg1 interface { // $ implements=pkg1.ExportedOnly implements=pkg1.SecretIface SPURIOUS: implements=pkg2.SecretIface
		Exported()
		secret()
	}
	_, _, _, _ = valid, ptrValid, valPtrValid, anonIfacePkg1
}
