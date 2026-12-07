// Executable reference decision, not production translator code.
// Every fact must be established from decoded operands / dataflow / host queries.
export function decide(x) {
  if (!x || x.hostNative16!==true || !Number.isInteger(x.shaderModel) || x.shaderModel<62) return "host";
  if (x.contractVersion!==1 || !["console-rne","existing-bit-parity"].includes(x.intent)) return "identity";
  if (!["v_pk_add_f16","v_pk_mul_f16"].includes(x.op)) return "opcode";
  if (x.roundMode!==0 || x.denormMode!==3 || x.fp16OverflowClamp!==false || x.exceptionStateUnobservable!==true) return "mode";
  if (x.clamp!==false || x.omod!==0 || x.negLo!==0 || x.negHi!==0 || x.abs!==false) return "modifier";
  if (x.selectorsProven!==true || x.registerOperands!==true || x.execGuardPreserved!==true) return "selection";
  if (x.nanImpossible!==true && x.nanBitsAndExceptionsProven!==true) return "nan";
  if (x.intent==="existing-bit-parity" && x.legacyParityProven!==true) return "legacy-rounding";
  if (x.intent==="console-rne" && x.semanticCorrectionAuthorized!==true) return "semantic-correction";
  if (x.nativeSemanticsValidated!==true) return "validation";
  return "eligible";
}
function run(){
  const base={hostNative16:true,shaderModel:66,contractVersion:1,intent:"existing-bit-parity",op:"v_pk_add_f16",roundMode:0,denormMode:3,fp16OverflowClamp:false,exceptionStateUnobservable:true,clamp:false,omod:0,negLo:0,negHi:0,abs:false,selectorsProven:true,registerOperands:true,execGuardPreserved:true,nanImpossible:true,legacyParityProven:true,nativeSemanticsValidated:true};
  const cases=[
    [{}, "eligible"],[{op:"v_pk_mul_f16"},"eligible"],[{hostNative16:false},"host"],[{shaderModel:61},"host"],[{contractVersion:2},"identity"],
    [{op:"v_pk_fma_f16"},"opcode"],[{op:"v_pk_fmac_f16"},"opcode"],[{op:"v_pk_min_f16"},"opcode"],[{op:"v_pk_max_f16"},"opcode"],
    [{roundMode:"unknown"},"mode"],[{roundMode:3},"mode"],[{roundMode:1},"mode"],[{roundMode:2},"mode"],[{denormMode:0},"mode"],[{denormMode:1},"mode"],[{denormMode:2},"mode"],[{fp16OverflowClamp:true},"mode"],[{exceptionStateUnobservable:false},"mode"],
    [{clamp:true},"modifier"],[{negLo:1},"modifier"],[{negHi:2},"modifier"],[{omod:1},"modifier"],[{abs:true},"modifier"],[{selectorsProven:false},"selection"],[{registerOperands:false},"selection"],[{execGuardPreserved:false},"selection"],
    [{nanImpossible:false},"nan"],[{nanImpossible:false,nanBitsAndExceptionsProven:true},"eligible"],[{legacyParityProven:false},"legacy-rounding"],
    [{intent:"console-rne",legacyParityProven:false},"semantic-correction"],[{intent:"console-rne",legacyParityProven:false,semanticCorrectionAuthorized:true},"eligible"],[{nativeSemanticsValidated:false},"validation"],
  ];
  for(const [overrides,want] of cases){let actual=decide({...base,...overrides});if(actual!==want)throw Error(JSON.stringify({overrides,want,actual}));}
  // Unknown facts cannot implicitly become false or known. Test absence individually.
  let absence=0;
  for(const name of Object.keys(base)){
    let input={...base};delete input[name];
    if(decide(input)==="eligible")throw Error("accepted unknown "+name);
    absence++;
  }
  return {cases:cases.length,absence,status:"pass"};
}
console.log(JSON.stringify(run(),null,2));
