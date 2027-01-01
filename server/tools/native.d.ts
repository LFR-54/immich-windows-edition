// Declarations of the Windows contract. Contract of native_core/src/{image,io}.rs and native_core_node/src/lib.rs.
export type Profile = 'srgb' | 'p3';
export type Fit = 'inside' | 'outside';
export type Format = 'webp' | 'jpeg' | 'jxl';
export type Effort = 'low' | 'medium' | 'high' | 'max';
export type Step = 'rotate90' | 'rotate180' | 'rotate270' | 'mirrorHorizontal' | 'mirrorVertical';
export type Decode = {profile: Profile;strict: boolean;orientation?: number;size?: number};
export type Transform = {steps: Step[];fit: Fit;size?: number;crop?: {left:number;top:number;width:number;height:number}};
export type Encode = {format: Format;quality:number;progressive:boolean;effort: Effort;decodingTier: number};
export type Dimensions = {width:number;height:number};
export function version():string;
export function vipsVersion():string;
export function imageDimensions(input:string|Buffer):Promise<Dimensions>;
export function decodeImage(input:string|Buffer,options:Decode):Promise<Bitmap>;
export class Bitmap {
  readonly width:number;
  readonly height:number;
  readonly isTransparent:boolean;
  save(path:string,encode:Encode,transform:Transform):Promise<void>;
  pixels(transform:Transform):Promise<Dimensions & {data:Buffer}>;
  close():void;
}
